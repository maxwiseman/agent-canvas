import Foundation
import Observation

/// Owns the open document and its connection. Keep the current editor alive
/// until a replacement document and all of its recovery state can be opened.
@Observable @MainActor
final class Library {
  struct File: Identifiable {
    let id: URL
    let name: String
    let modified: Date
    let opened: Date?
  }
  var studio: Studio?
  private(set) var client: CanvasClient?
  private(set) var projects: [ProjectHead] = []
  private(set) var deviceFiles: [File] = []
  @ObservationIgnored private var loading: Task<Void, Never>?
  private(set) var refreshing = false
  var busy = false
  var failure: String?
  private var active = true
  @ObservationIgnored private var attemptedStartup = false

  func start() {
    guard !attemptedStartup else { return }
    attemptedStartup = true
    do {
      if let saved = try SessionVault.read() { client = CanvasClient(saved) }
    } catch { failure = "Sign in to reconnect your cloud projects." }
    refresh()
  }

  func home() {
    perform {
      try await self.flush()
      self.closeEditor()
      self.refresh()
    }
  }

  private func closeEditor() {
    studio?.sheet = nil
    studio?.room?.stop(discardDraft: false)
    studio = nil
  }

  func scene(active: Bool) {
    self.active = active
    if active {
      if studio == nil, attemptedStartup { refresh() }
      studio?.room?.resume()
    } else {
      studio?.room?.pause()
    }
  }

  private func readLocalFiles() throws {
    let files = try CanvasFiles.directory("Local")
    let urls = try FileManager.default.contentsOfDirectory(
      at: files, includingPropertiesForKeys: [.contentModificationDateKey, .isRegularFileKey],
      options: .skipsHiddenFiles)
    let opened = CanvasFiles.opened(in: files)
    let previous = Dictionary(uniqueKeysWithValues: deviceFiles.map { ($0.id, $0) })
    // The browser needs only the title. Leave layer and chat decoding for
    // visible previews, and skip unchanged files on subsequent foregrounds.
    struct Header: Decodable { let name: String }
    let decoder = JSONDecoder()
    deviceFiles = urls.compactMap { url -> File? in
      guard url.pathExtension == "canvas",
        let info = try? url.resourceValues(forKeys: [
          .contentModificationDateKey, .isRegularFileKey,
        ]),
        info.isRegularFile == true
      else { return nil }
      let modified = info.contentModificationDate ?? .distantPast
      let name: String
      if let old = previous[url], old.modified == modified, modified != .distantPast {
        name = old.name
      } else {
        name =
          (try? decoder.decode(Header.self, from: Data(contentsOf: url, options: .mappedIfSafe))
            .name)
          ?? "Unreadable file"
      }
      return File(id: url, name: name, modified: modified, opened: opened[url.lastPathComponent])
    }.sorted { $0.modified > $1.modified }
  }

  func perform(_ operation: @escaping @MainActor () async throws -> Void) {
    guard !busy else { return }
    cancelRefresh()
    busy = true
    failure = nil
    Task {
      defer { busy = false }
      do { try await operation() } catch is CancellationError {} catch {
        self.failure = error.localizedDescription
        if (error as? CanvasIssue)?.status == 401 && studio?.room == nil && client != nil {
          await client?.cache.clear()
          client = nil
          projects = []
          try? SessionVault.remove()
        }
      }
    }
  }

  private func switchTo(_ next: Studio, discardOldDraft: Bool = false) {
    let previous = studio
    previous?.room?.stop(discardDraft: discardOldDraft)
    previous?.sheet = nil
    studio = next
    next.prepareMedia()
    if active { next.room?.resume() }
  }

  private func installLocal(_ doc: Payload, url: URL, save: Bool = true) throws {
    let next = try Studio(doc)
    if save { try CanvasFiles.write(doc.encoded(), to: url) }
    next.onLocalChange = { [weak next] value in
      do { try CanvasFiles.write(value.encoded(), to: url) } catch {
        next?.issue(CanvasIssue("Could not save this project. Export a copy before closing."))
      }
    }
    switchTo(next)
    try? CanvasFiles.markOpened(url)
  }

  private func openLocal(_ url: URL) throws {
    let bytes = try Data(contentsOf: url)
    let validated = try Engine.perform(Payload(data: bytes), ["type": "validate"])["document"]
    try installLocal(validated, url: url, save: false)
  }

  private func installCloud(_ head: ProjectHead, with client: CanvasClient, discard: Bool = false)
    async throws
  {
    let remote = try await client.json("/api/projects/" + head.id)
    let next = try Studio(remote["document"])
    next.room = try ProjectRoom(client: client, remote: remote, editor: next, restore: !discard)
    switchTo(next, discardOldDraft: discard)
    // Recording Recents must not delay opening an editor or starting a guide.
    Task { try? await client.markOpened(head) }
  }

  private func flush() async throws {
    if let room = studio?.room, room.dirty { try await room.flush() }
  }

  private func cancelRefresh() {
    loading?.cancel()
    loading = nil
    refreshing = false
  }

  func refresh() {
    cancelRefresh()
    do { try readLocalFiles() } catch { failure = error.localizedDescription }
    guard let client else { return }
    refreshing = true
    loading = Task { [weak self] in
      defer {
        if !Task.isCancelled { self?.refreshing = false }
      }
      do {
        let projects = try await client.projects()
        if !Task.isCancelled { self?.projects = projects }
      } catch {
        guard let self, !Task.isCancelled else { return }
        if (error as? CanvasIssue)?.status == 401 && studio == nil {
          await client.cache.clear()
          guard !Task.isCancelled, self.client === client else { return }
          self.client = nil
          projects = []
          try? SessionVault.remove()
          failure = "Sign in again to open your cloud projects."
        } else {
          failure = error.localizedDescription
        }
      }
    }
  }
  func choose(_ file: File) {
    perform {
      try await self.flush()
      try self.openLocal(file.id)
    }
  }
  func choose(_ project: ProjectHead) {
    guard let client else { return }
    perform {
      try await self.flush()
      try await self.installCloud(project, with: client)
    }
  }

  func create(
    sample: Bool = false, name: String? = nil, cloud: Bool? = nil,
    assets: [BrandAsset] = [], brief: String = ""
  ) {
    let destination = cloud == false ? nil : client
    perform {
      try await self.flush()
      let doc: Payload
      if assets.isEmpty {
        let original = try Engine.new(sample: sample)
        if let name {
          doc = try CanvasFiles.renamed(original, name: name)
        } else {
          doc = original
        }
      } else {
        doc = try await BrandAsset.project(
          name: name ?? "", assets: assets, brief: brief, client: destination)
      }
      try await self.saveNew(doc, client: destination)
      if !assets.isEmpty, let s = self.studio, let agent = s.doc.agents.first {
        s.openAgent(agent.id)
        s.room?.run(agent.id, index: 0)
      }
    }
  }
  private func saveNew(_ doc: Payload, client: CanvasClient?) async throws {
    if let client {
      let head = try await ProjectHead(client.create(doc))
      try await installCloud(head, with: client)
    } else {
      let url = try CanvasFiles.directory("Local").appending(path: UUID().uuidString + ".canvas")
      try installLocal(doc, url: url)
    }
  }

  func change(
    _ project: BrowserProject, action: ProjectAction, name: String,
    onSuccess: @escaping @MainActor () -> Void
  ) {
    perform {
      switch project {
      case .local(let file):
        try CanvasFiles.change(file, action: action, name: name)
      case .cloud(let project):
        guard let client = self.client else {
          throw CanvasIssue("Sign in to manage cloud projects.")
        }
        try await client.change(project, action: action, name: name)
      }
      onSuccess()
      self.refresh()
    }
  }

  func uploadCopy() {
    guard let client, let current = studio else { return }
    perform {
      let snapshot = current.generation
      let bytes = try await current.media.portable(current.doc, client: current.room?.client)
      let newDoc = try await ImageLibrary().importFile(bytes, client: client)
      guard snapshot == current.generation else {
        throw CanvasIssue("The project changed. Save the latest copy again.")
      }
      try await self.saveNew(newDoc, client: client)
    }
  }
  func importFile(_ url: URL, cloud: Bool = false) {
    perform {
      if cloud && self.client == nil { throw CanvasIssue("Sign in to import to the cloud.") }
      let destination = cloud ? self.client : nil
      try await self.flush()
      let access = url.startAccessingSecurityScopedResource()
      defer { if access { url.stopAccessingSecurityScopedResource() } }
      let data = try Data(contentsOf: url, options: .mappedIfSafe)
      let doc = try await ImageLibrary().importFile(data, client: destination)
      try await self.saveNew(doc, client: destination)
    }
  }
  func discardLocalEdits() {
    guard let room = studio?.room else { return }
    perform {
      let info = try await room.client.json(room.path + "?head=1")
      try await self.installCloud(ProjectHead(info), with: room.client, discard: true)
    }
  }
  func signIn(email: String, password: String, invite: String?) {
    perform {
      let service = try await CanvasClient.connect(
        email: email.trimmingCharacters(in: .whitespacesAndNewlines), password: password,
        invite: invite)
      if let room = self.studio?.room,
        service.login.email.lowercased() != room.client.login.email.lowercased()
      {
        throw CanvasIssue("Reconnect with the account that owns this project.")
      }
      try SessionVault.write(service.login)
      self.client = service
      self.projects = try await service.projects()
      if let room = self.studio?.room,
        let head = self.projects.first(where: { $0.id == room.projectID })
      {
        try await self.installCloud(head, with: service)
      } else {
        self.studio?.sheet = nil
      }
    }
  }
  func signOut() {
    guard let client else { return }
    perform {
      try await self.flush()
      try SessionVault.remove()
      self.client = nil
      self.projects = []
      if self.studio?.room != nil {
        self.closeEditor()
        self.refresh()
      } else {
        self.studio?.sheet = nil
      }
      do { try await client.signOut() } catch {
        throw CanvasIssue("Signed out here. The server did not confirm sign-out.")
      }
    }
  }
}
