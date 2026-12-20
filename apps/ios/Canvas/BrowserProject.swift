import Foundation
import UIKit

enum ProjectAction: String { case rename, duplicate, delete }

enum BrowserProject: Identifiable {
  case local(Library.File)
  case cloud(ProjectHead)

  var id: String {
    switch self {
    case .local(let file): "local-" + file.id.lastPathComponent
    case .cloud(let project): project.id
    }
  }
  var name: String {
    switch self {
    case .local(let file): file.name
    case .cloud(let project): project.name
    }
  }
  var modified: Date {
    switch self {
    case .local(let file): file.modified
    case .cloud(let project): project.date ?? .distantPast
    }
  }
  var opened: Date? {
    switch self {
    case .local(let file): file.opened
    case .cloud(let project): project.opened
    }
  }
  var cloud: Bool {
    if case .cloud = self { return true }
    return false
  }
  var previewKey: String {
    switch self {
    case .cloud(let p): "\(p.id)-\(p.revision)"
    case .local: "\(id)-\(modified.timeIntervalSince1970)"
    }
  }

  // Keep rendered local previews in memory while switching between Projects
  // and the editor. The file modification date is part of the key.
  @MainActor private static let localPreviews: NSCache<NSString, UIImage> = {
    let cache = NSCache<NSString, UIImage>()
    cache.totalCostLimit = 24 * 1024 * 1024
    cache.countLimit = 64
    return cache
  }()

  @MainActor func preview(using client: CanvasClient?) async throws -> UIImage? {
    try Task.checkCancellation()
    switch self {
    case .cloud(let p):
      guard let client else { return nil }
      if let cached = await client.cache.read(previewKey) {
        if cached.isEmpty { return nil }
        if let image = UIImage(data: cached) { return image }
      }
      let bytes = try await client.send("/api/projects/\(p.id)/preview?v=\(p.revision)")
      try Task.checkCancellation()
      let picture = UIImage(data: bytes)
      if bytes.isEmpty || picture != nil {
        await client.cache.put(bytes, for: previewKey)
      }
      return picture
    case .local(let file):
      let key = previewKey as NSString
      if let cached = Self.localPreviews.object(forKey: key) { return cached }
      let doc = try Payload(data: Data(contentsOf: file.id, options: .mappedIfSafe))
      let preview = try await Self.image(doc)
      if let preview, let image = preview.cgImage {
        Self.localPreviews.setObject(preview, forKey: key, cost: image.bytesPerRow * image.height)
      }
      return preview
    }
  }
  @MainActor static func image(_ doc: Payload) async throws -> UIImage? {
    let s = try Studio(doc)
    guard let page = doc.pages.first(where: { $0.children.contains { !$0["hidden"].bool } }) else {
      return nil
    }
    if page.id != s.pageID { s.go(page.id) }
    guard let bounds = s.board.bounds else { return nil }
    _ = try await s.media.load(document: Payload(["pages": [page.raw]]), client: nil)
    try Task.checkCancellation()
    return try ScenePainter().render(
      s, selection: [], scale: 520 / max(1, bounds.width, bounds.height))
  }
}

extension CanvasFiles {
  static func opened(in directory: URL) -> [String: Date] {
    guard let data = try? Data(contentsOf: directory.appending(path: ".opened.json")) else {
      return [:]
    }
    return (try? JSONDecoder().decode([String: Date].self, from: data)) ?? [:]
  }
  static func markOpened(_ file: URL, date: Date? = Date()) throws {
    let directory = file.deletingLastPathComponent()
    var times = opened(in: directory)
    times[file.lastPathComponent] = date
    try write(JSONEncoder().encode(times), to: directory.appending(path: ".opened.json"))
  }

  static func renamed(_ doc: Payload, name: String) throws -> Payload {
    let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
    guard BrowserName.valid(trimmed) else { throw CanvasIssue("Choose a short project name.") }
    var fields = doc.fields
    fields["name"] = trimmed
    return try Engine.perform(Payload(fields), ["type": "validate"])["document"]
  }

  static func change(_ file: Library.File, action: ProjectAction, name: String) throws {
    let url = file.id
    guard
      try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
        == file.modified
    else { throw CanvasIssue("The file has changed. Refresh Projects and try again.") }
    if action == .delete {
      try FileManager.default.removeItem(at: url)
      try? markOpened(url, date: nil)
      return
    }
    let doc = try renamed(Payload(data: Data(contentsOf: url)), name: name)
    let target =
      action == .duplicate
      ? url.deletingLastPathComponent().appending(path: UUID().uuidString + ".canvas") : url
    try write(doc.encoded(), to: target)
  }
}
