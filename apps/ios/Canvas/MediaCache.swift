import Foundation

/// A cache entry is usable only after opening an authenticated project. Durable
/// local documents and unsent edits live in Application Support, outside this cache.
actor MediaCache {
  private let folder: URL
  private var active = true
  private let budget: Int
  private var written = 0
  private var writes = 0
  private let limit = 2 * 1024 * 1024

  init(token: String, directory: URL = .cachesDirectory, budget: Int = 192 * 1024 * 1024) {
    folder = directory.appending(path: "CanvasMedia").appending(
      path: CanvasFiles.hash(Data(token.utf8)))
    self.budget = budget
  }

  private func url(_ key: String) -> URL? {
    guard active, !key.isEmpty, key.utf8.count < 128,
      key.allSatisfy({ $0.isHexDigit || $0 == "-" })
    else { return nil }
    return folder.appending(path: key)
  }

  func read(_ key: String) -> Data? {
    guard let file = url(key),
      let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= limit,
      let data = try? Data(contentsOf: file), data.count <= limit
    else { return nil }
    if key.count == 64 && CanvasFiles.hash(data) != key {
      try? FileManager.default.removeItem(at: file)
      return nil
    }
    try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: file.path)
    return data
  }

  func put(_ data: Data, for key: String) {
    guard data.count <= limit, let file = url(key) else { return }
    do {
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      try CanvasFiles.write(data, to: file)
      written += data.count
      writes += 1
      // Recheck both caps in batches. Blank previews can be zero bytes.
      if writes == 1 || writes >= 64 || written >= min(budget, 4 * 1024 * 1024) {
        trim()
        written = 0
        writes = 1
      }
    } catch { /* Low storage must not block opening a project. */  }
  }

  private func trim() {
    let fields: Set<URLResourceKey> = [.contentModificationDateKey, .fileSizeKey]
    guard
      let files = try? FileManager.default.contentsOfDirectory(
        at: folder, includingPropertiesForKeys: Array(fields), options: .skipsHiddenFiles)
    else { return }
    var total = 0
    let items = files.compactMap { url -> (URL, Date, Int)? in
      guard let info = try? url.resourceValues(forKeys: fields), let size = info.fileSize else {
        return nil
      }
      total += size
      return (url, info.contentModificationDate ?? .distantPast, size)
    }
    var left = items.count
    if total <= budget && left <= 1500 { return }
    for (file, _, size) in items.sorted(by: { $0.1 < $1.1 }) {
      if total <= budget && left <= 1500 { break }
      try? FileManager.default.removeItem(at: file)
      total -= size
      left -= 1
    }
  }

  func clear() {
    active = false
    try? FileManager.default.removeItem(at: folder)
  }
}
