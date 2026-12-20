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
  }
  var studio: Studio?
  private(set) var client: CanvasClient?
  private(set) var projects: [ProjectHead] = []
  private(set) var deviceFiles: [File] = []
  private(set) var fileID: URL?
  var busy = false
  var failure: String?
  private var active = true
  @ObservationIgnored private var attemptedStartup = false

  func start() {
    guard !attemptedStartup else { return }
    attemptedStartup = true
    do {
      try readLocalFiles()
      if let recent = deviceFiles.first {
        try openLocal(recent.id)
      } else {
        try installLocal(CanvasFiles.localDocument(), url: CanvasFiles.exampleURL())
      }
    } catch { self.failure = error.localizedDescription }
    do { if let saved = try SessionVault.read() { client = CanvasClient(saved) } } catch {
      studio?.notice("Sign in to reconnect your cloud projects.")
    }
  }

  func scene(active: Bool) {
    self.active = active
    if active { studio?.room?.resume() } else { studio?.room?.pause() }
  }

  private func readLocalFiles() throws {
    let urls = try FileManager.default.contentsOfDirectory(
      at: CanvasFiles.directory("Local"), includingPropertiesForKeys: [.contentModificationDateKey],
      options: .skipsHiddenFiles)
    deviceFiles = urls.filter { $0.pathExtension == "canvas" }.map { url in
      let when = try? url.resourceValues(forKeys: [.contentModificationDateKey])
        .contentModificationDate
      let name = (try? Payload(data: Data(contentsOf: url)).name) ?? "Unreadable file"
      return File(id: url, name: name, modified: when ?? .distantPast)
    }.sorted { $0.modified > $1.modified }
  }

  func perform(_ operation: @escaping @MainActor () async throws -> Void) {
    guard !busy else { return }
    busy = true
    failure = nil
    Task {
      defer { busy = false }
      do { try await operation() } catch is CancellationError {} catch {
        self.failure = error.localizedDescription
        if (error as? CanvasIssue)?.status == 401 && studio?.room == nil && client != nil {
          client = nil
          projects = []
          try? SessionVault.remove()
        }
      }
    }
  }

  private func switchTo(_ next: Studio, file: URL? = nil, discardOldDraft: Bool = false) {
    let previous = studio
    previous?.room?.stop(discardDraft: discardOldDraft)
    previous?.sheet = nil
    studio = next
    fileID = file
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
    switchTo(next, file: url)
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
  }

  private func flush() async throws {
    if let room = studio?.room, room.dirty { try await room.flush() }
  }

  func refresh() {
    perform {
      try self.readLocalFiles()
      if let client = self.client { self.projects = try await client.projects() }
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

  func create(sample: Bool = false) {
    perform {
      try await self.flush()
      try await self.saveNew(Engine.new(sample: sample))
    }
  }
  private func saveNew(_ doc: Payload) async throws {
    if let client {
      let head = try await ProjectHead(client.create(doc))
      try await installCloud(head, with: client)
    } else {
      let url = try CanvasFiles.directory("Local").appending(path: UUID().uuidString + ".canvas")
      try installLocal(doc, url: url)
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
      try await self.saveNew(newDoc)
    }
  }
  func importFile(_ url: URL) {
    perform {
      try await self.flush()
      let access = url.startAccessingSecurityScopedResource()
      defer { if access { url.stopAccessingSecurityScopedResource() } }
      let data = try Data(contentsOf: url, options: .mappedIfSafe)
      let doc = try await ImageLibrary().importFile(data, client: self.client)
      try await self.saveNew(doc)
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
        self.studio?.sheet = .project
      }
    }
  }
  func signOut() {
    guard let client else { return }
    perform {
      try await self.flush()
      if self.studio?.room != nil {
        try self.readLocalFiles()
        if let file = self.deviceFiles.first {
          try self.openLocal(file.id)
        } else {
          try self.installLocal(CanvasFiles.localDocument(), url: CanvasFiles.exampleURL())
        }
      }
      try SessionVault.remove()
      self.client = nil
      self.projects = []
      self.studio?.sheet = .project
      do { try await client.signOut() } catch {
        throw CanvasIssue("Signed out here. The server did not confirm sign-out.")
      }
    }
  }
}
