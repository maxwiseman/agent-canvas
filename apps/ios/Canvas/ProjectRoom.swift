import Foundation
import Observation

struct RunProgress {
  let id: String
  let agent: Int
  let index: Int
  let status: String
  let phase: String
  var active: Bool { ["running", "starting"].contains(status) }

  static func key(_ agent: Int, _ index: Int) -> String { "\(agent).\(index)" }
}

struct StreamPreview {
  var next = 0
  var text = ""
  var trace = [Payload]()
  var activity = "Designing…"
  var state: PortraitState = .inspect
  mutating func append(sequence: Int, chunk: Payload) {
    if sequence < next { return }
    next = sequence + 1
    switch chunk["type"].text {
    case "text-delta":
      state = .reply
      if text.utf8.count < 32_768 { text += chunk["delta"].text }
    case "data-activity":
      let data = chunk["data"]
      if data["reset"].bool {
        text = ""
        // An interrupted model call can replay. Keep only committed steps.
        trace = Array(trace.prefix(max(0, data["traceLength"].int)))
      }
      let item = data["item"]
      let index = data["index"].int
      if data["index"].exists, item.exists, (0..<128).contains(index) {
        if index == trace.count {
          trace.append(item)
        } else if trace.indices.contains(index) {
          trace[index] = item
        }
      }
      (state, activity) = PortraitState.action(
        tool: data["tool"].text, phase: data["phase"].text)
    default: break
    }
  }
}

@MainActor @Observable
final class ProjectRoom {
  private struct Pending {
    let document: Payload
    let body: Payload
    var id: String { body["mutationId"].text }
    var patch: Bool { body["changes"].exists }
  }
  private struct Receipt {
    let id: String
    let continuation: CheckedContinuation<Data?, any Error>
  }

  let client: CanvasClient
  let projectID: String
  var path: String { "/api/projects/" + projectID }
  private(set) var revision: Int
  private(set) var dirty = false
  private(set) var live = false
  private(set) var conflict = false
  private(set) var issue: String?
  private(set) var runs = [String: RunProgress]()
  private(set) var latestAgent: Int?
  private(set) var streams = [String: StreamPreview]()
  private var starting = Set<String>()
  private var requested = [String: Int]()
  private var base: Payload
  private var pending: Pending?
  private var receipt: Receipt?
  private var inbox = [Payload]()
  private var resync = false
  private var subscriptions = Set<String>()
  private var failures = 0
  private var lastInput = Date.distantPast
  private var heartbeat = Date.distantPast
  private var foreground = false
  private var closed = false
  private var active = false
  @ObservationIgnored private weak var editor: Studio?
  @ObservationIgnored private var socket: URLSessionWebSocketTask?
  @ObservationIgnored private var consumer: Task<Void, Never>?
  @ObservationIgnored private var reconnect: Task<Void, Never>?
  @ObservationIgnored private var idle: Task<Void, Never>?
  @ObservationIgnored private var scheduled: Task<Void, Never>?
  @ObservationIgnored private var uploading: Task<Void, any Error>?
  @ObservationIgnored private var refreshing: Task<Void, Never>?
  @ObservationIgnored private var responseTimeout: Task<Void, Never>?
  @ObservationIgnored private let draft: URL
  static let idleLimit: TimeInterval = 60

  var status: String {
    if conflict { return "Conflict" }
    if issue != nil { return "Check sync" }
    return dirty ? "Saving…" : "Saved"
  }
  init(client: CanvasClient, remote: Payload, editor: Studio, restore: Bool = true) throws {
    self.client = client
    self.editor = editor
    let head = try ProjectHead(remote)
    projectID = head.id
    revision = head.revision
    base = remote["document"]
    draft = try CanvasFiles.draftURL(user: client.login.email, id: head.id)
    if restore && FileManager.default.fileExists(atPath: draft.path) {
      let saved = try Payload(data: Data(contentsOf: draft))
      let old = saved["base"]
      let working = saved["working"]
      if saved["pending"].exists {
        // Retry the same mutation before merging a newer server snapshot.
        // The server may have accepted it just before the app suspended.
        pending = Pending(document: saved["pending"]["document"], body: saved["pending"]["body"])
        base = old
        revision = saved["revision"].int
        resync = true
        try editor.receive(working)
      } else {
        do { try editor.receive(Engine.rebase(working, from: old, onto: base)) } catch {
          try editor.receive(working)
          conflict = true
          issue = "An offline edit overlaps a newer cloud edit. Save a copy to keep both."
        }
      }
      dirty = true
    }
  }
  func resume() {
    if closed { return }
    foreground = true
    activity()
    if dirty { schedule(after: 0) }
  }
  func pause() {
    foreground = false
    leave()
    if dirty && !conflict {
      saveDraft()
      Task { [weak self] in try? await self?.flush() }
    }
  }
  func stop(discardDraft: Bool = false) {
    closed = true
    leave()
    scheduled?.cancel()
    refreshing?.cancel()
    if discardDraft { clearDraft() }
  }
  private func saveDraft() {
    guard !closed, let editor else { return }
    var data: Fields = ["working": editor.doc.raw, "base": base.raw, "revision": revision]
    if let pending {
      data["pending"] = ["body": pending.body.raw, "document": pending.document.raw]
    }
    do { try CanvasFiles.write(Payload(data).encoded(), to: draft) } catch {
      editor.issue(CanvasIssue("Could not save the offline copy. Keep the project open."))
    }
  }
  private func clearDraft() {
    guard FileManager.default.fileExists(atPath: draft.path) else { return }
    do { try FileManager.default.removeItem(at: draft) } catch {
      editor?.issue(CanvasIssue("Could not remove the synchronized local draft."))
    }
  }
  func activity() {
    guard foreground, !closed, !conflict else { return }
    lastInput = Date()
    if !active {
      active = true
      connect()
      idle = Task { [weak self] in
        while !Task.isCancelled {
          guard let interval = self?.lastInput.timeIntervalSinceNow else { return }
          let remaining = Self.idleLimit + interval
          if remaining <= 0 {
            self?.leave()
            return
          }
          do { try await Task.sleep(for: .seconds(remaining)) } catch { return }
        }
      }
      if dirty { schedule(after: 0.2) }
    } else if live && lastInput.timeIntervalSince(heartbeat) >= 15 {
      heartbeat = lastInput
      send(["type": "active"])
    }
  }
  private func leave() {
    active = false
    idle?.cancel()
    reconnect?.cancel()
    disconnect()
  }
  private func disconnect() {
    live = false
    subscriptions.removeAll()
    socket?.cancel(with: .goingAway, reason: nil)
    socket = nil
    consumer?.cancel()
    finishReceipt(.success(nil))
  }
  private func connect() {
    guard active, !closed, !conflict, socket == nil else { return }
    let task = client.socket(project: projectID)
    socket = task
    heartbeat = Date()
    task.resume()
    let after = revision
    consumer = Task { [weak self] in
      do {
        try await task.send(.string("{\"type\":\"sync\",\"after\":\(after)}"))
        while !Task.isCancelled {
          let message = try await task.receive()
          guard let self, self.socket === task else { return }
          let data: Data
          switch message {
          case .data(let d): data = d
          case .string(let text): data = Data(text.utf8)
          @unknown default: continue
          }
          try self.take(Payload(data: data))
        }
      } catch { self?.lost(task) }
    }
  }
  private func lost(_ task: URLSessionWebSocketTask) {
    guard socket === task else { return }
    disconnect()
    guard active, !closed, !conflict else { return }
    failures = min(failures + 1, 5)
    let delay = min(12, 1 << failures)
    reconnect = Task { [weak self] in
      do { try await Task.sleep(for: .seconds(delay)) } catch { return }
      guard let self, self.active, !self.closed else { return }
      // The same authenticated API keeps active editing possible if a
      // network blocks upgrades. Background clients never poll.
      if self.failures > 1 {
        do {
          let head = try await client.json(path + "?head")
          if head["revision"].int > revision { requestSnapshot() }
          let status = try await client.json(path + "/runs")
          if active { observe(status["runs"].array) }
        } catch let e as CanvasIssue where e.status == 401 { problem(e) } catch {}
      }
      connect()
    }
  }
  private func send(_ fields: Fields) {
    guard let task = socket,
      let data = try? JSONSerialization.data(withJSONObject: fields, options: .sortedKeys)
    else { return }
    let text = String(decoding: data, as: UTF8.self)
    Task { [weak self] in
      do { try await task.send(.string(text)) } catch { self?.lost(task) }
    }
  }
  private func finishReceipt(_ result: Result<Data?, any Error>) {
    let current = receipt
    receipt = nil
    responseTimeout?.cancel()
    current?.continuation.resume(with: result)
  }
  private func take(_ message: Payload) throws {
    switch message["type"].text {
    case "ack" where message["mutationId"].text == receipt?.id:
      finishReceipt(.success(try message["head"].encoded()))
    case "rejected" where message["mutationId"].text == receipt?.id:
      finishReceipt(.failure(CanvasIssue(message["error"].text, status: message["status"].int)))
    case "edits":
      inbox.append(contentsOf: message["entries"].array)
      drain()
    case "snapshot", "synced":
      live = true
      failures = 0
      if message["head"]["revision"].int > max(revision, inbox.last?["revision"].int ?? 0) {
        requestSnapshot()
      }
    case "runs": observe(message["runs"].array)
    case "chat":
      let frame = message["frame"]
      let id = frame["requestId"].text
      if frame["type"].text == "chunk", streams[id] != nil {
        streams[id]?.append(sequence: frame["sequence"].int, chunk: frame["chunk"])
      }
    default: break
    }
  }
  private func observe(_ rows: [Payload]) {
    var all = [String: RunProgress]()
    var watching = Set<String>()
    var latest: (revision: Int, agent: Int)?
    let agents = editor?.doc.agents ?? []
    for row in rows {
      let id = row["id"].text
      let agent = Int(row["agentId"].text) ?? row["agentId"].int
      let index = row["note"].int
      let key = RunProgress.key(agent, index)
      let baseRevision = row["baseRevision"].int
      if baseRevision > (latest?.revision ?? -1),
        let owner = agents.first(where: { $0.id == agent }),
        owner["notes"].array.indices.contains(index)
      {
        latest = (baseRevision, agent)
      }
      if all[key] != nil { continue }
      let run = RunProgress(
        id: id, agent: agent, index: index, status: row["status"].text, phase: row["phase"].text)
      all[key] = run
      if run.active {
        watching.insert(id)
        if streams[id] == nil { streams[id] = StreamPreview() }
        if live && subscriptions.insert(id).inserted {
          let frame: Fields = [
            "type": "resume", "id": id, "requestId": id, "headers": Fields(), "body": Fields(),
          ]
          send(["type": "chat", "frame": frame])
        }
      } else if row["revision"].int > revision {
        requestSnapshot()
      }
    }
    subscriptions.formIntersection(watching)
    streams = streams.filter { watching.contains($0.key) }
    latestAgent = latest?.agent
    runs = all
  }
  func progress(_ agent: Int, _ index: Int) -> RunProgress? {
    let key = RunProgress.key(agent, index)
    if starting.contains(key) {
      return RunProgress(id: "", agent: agent, index: index, status: "starting", phase: "starting")
    }
    return runs[key]
  }
  func run(_ agent: Int, index: Int) {
    let key = RunProgress.key(agent, index)
    guard !closed, progress(agent, index)?.active != true else { return }
    activity()
    starting.insert(key)
    Task { [weak self] in
      guard let self else { return }
      defer { starting.remove(key) }
      do {
        try await flush()
        guard !closed,
          let note = editor?.doc.agents.first(where: { $0.id == agent })?["notes"].array.indices,
          note.contains(index)
        else { return }
        let rev = requested[key] ?? revision
        requested[key] = rev
        let row = try await client.json(
          path + "/runs", "POST", ["baseRevision": rev, "agentId": agent, "note": index])
        requested.removeValue(forKey: key)
        if !closed {
          let list = try await client.json(path + "/runs")
          observe(list["runs"].array.isEmpty ? [row] : list["runs"].array)
        }
      } catch {
        if (error as? CanvasIssue)?.status == 409 {
          requested.removeValue(forKey: key)
          requestSnapshot()
        }
        editor?.issue(error)
      }
    }
  }

  // Apply each journal entry against its predecessor, then reapply only
  // the unsaved local properties. An overlapping edit becomes a recoverable copy.
  private func drain() {
    guard pending == nil, !closed, !conflict, refreshing == nil else { return }
    if resync {
      requestSnapshot()
      return
    }
    var doc = base
    var next = revision
    do {
      for entry in inbox {
        let number = entry["revision"].int
        if number <= next { continue }
        guard number == next + 1 else {
          requestSnapshot()
          return
        }
        doc = try Engine.applying(entry["changes"], to: doc)
        next = number
      }
    } catch {
      requestSnapshot()
      return
    }
    inbox.removeAll()
    if next > revision { install(doc, revision: next) }
  }
  private func install(_ doc: Payload, revision next: Int) {
    guard let editor, !closed, !conflict else { return }
    do {
      let value = dirty ? try Engine.rebase(editor.doc, from: base, onto: doc) : doc
      try editor.receive(value)
      base = doc
      revision = next
      if dirty { saveDraft() }
    } catch {
      problem(
        CanvasIssue(
          "A different edit changed this property. Save a copy to keep both.", status: 409))
    }
  }
  private func requestSnapshot() {
    guard !closed, !conflict else { return }
    resync = true
    if pending != nil || refreshing != nil { return }
    resync = false
    refreshing = Task { [weak self] in
      guard let self else { return }
      do {
        let remote = try await client.json(path)
        let next = remote["revision"].int
        if next >= revision { install(remote["document"], revision: next) }
        refreshing = nil
        drain()
      } catch {
        refreshing = nil
        resync = true
        if !closed { problem(error) }
      }
    }
  }
  func edited() {
    guard !closed else { return }
    dirty = true
    saveDraft()
    if !conflict { schedule(after: 0.42) }
  }
  private func schedule(after seconds: TimeInterval) {
    scheduled?.cancel()
    scheduled = Task { [weak self] in
      do { try await Task.sleep(for: .seconds(seconds)) } catch { return }
      try? await self?.flush()
    }
  }
  private func problem(_ error: Error) {
    if closed { return }
    issue = error.localizedDescription
    let status = (error as? CanvasIssue)?.status
    if [401, 404, 409].contains(status ?? 0) {
      conflict = true
      leave()
    } else if active && (status == nil || status == 429 || (status ?? 0) >= 500) {
      schedule(after: 4)
    }
  }
  private func submit(_ upload: Pending) async throws -> Payload {
    // Send the same sorted body over both transports. Retries use the
    // original mutation ID, even after an interrupted WebSocket write.
    let data = try JSONSerialization.data(withJSONObject: upload.body.raw, options: .sortedKeys)
    if live, upload.patch, data.count < 380_000 {
      let result: Data? = try await withCheckedThrowingContinuation { continuation in
        receipt = Receipt(id: upload.id, continuation: continuation)
        responseTimeout = Task { [weak self] in
          do { try await Task.sleep(for: .seconds(4)) } catch { return }
          if self?.receipt?.id == upload.id { self?.finishReceipt(.success(nil)) }
        }
        send(upload.body.fields.merging(["type": "edit"]) { _, b in b })
      }
      if let result { return try Payload(data: result) }
    }
    let bytes = try await client.send(path, method: upload.patch ? "PATCH" : "PUT", data: data)
    return try Payload(data: bytes)
  }
  private func write() async throws {
    guard let editor, !closed else { return }
    if pending == nil {
      let changes = try Engine.changes(from: base, to: editor.doc)
      if changes.array.isEmpty {
        dirty = false
        base = editor.doc
        clearDraft()
        return
      }
      var body: Fields = ["baseRevision": revision, "mutationId": UUID().uuidString.lowercased()]
      let byteCount = try changes.encoded().count
      if changes.array.count > 10_000 || byteCount > 3_800_000 {
        body["document"] = editor.doc.raw
      } else {
        body["changes"] = changes.raw
      }
      pending = Pending(document: editor.doc, body: Payload(body))
      saveDraft()
    }
    guard let sent = pending else { return }
    let reply = try await submit(sent)
    guard !closed else { return }
    let next = reply["revision"].int
    let newer = try Engine.changes(from: sent.document, to: editor.doc)
    base = sent.document
    dirty = !newer.array.isEmpty
    pending = nil
    revision = next
    issue = nil
    if dirty { saveDraft() } else { clearDraft() }
    if next != sent.body["baseRevision"].int + 1 { requestSnapshot() } else { drain() }
  }
  func flush() async throws {
    if closed { return }
    if let uploading { return try await uploading.value }
    let work = Task<Void, any Error> { [weak self] in
      guard let self else { return }
      repeat {
        if conflict { throw CanvasIssue(issue ?? "Resolve your unsaved edits.", status: 409) }
        if let refreshing { await refreshing.value }
        if resync && pending == nil {
          requestSnapshot()
          await refreshing?.value
          if resync { throw CanvasIssue("Could not refresh this project.") }
        }
        if conflict { throw CanvasIssue(issue ?? "Resolve the conflict.", status: 409) }
        if dirty && !closed { try await write() }
      } while !closed && (dirty || refreshing != nil)
    }
    uploading = work
    defer { uploading = nil }
    do { try await work.value } catch {
      if let status = (error as? CanvasIssue)?.status, [400, 413, 422].contains(status) {
        pending = nil
        saveDraft()
      }
      problem(error)
      throw error
    }
  }
}
