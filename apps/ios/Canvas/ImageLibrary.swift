import CryptoKit
import Foundation
import ImageIO
import UIKit

enum CanvasFiles {
  static func directory(_ component: String) throws -> URL {
    let support = try FileManager.default.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    let folder = support.appending(path: "Canvas").appending(path: component)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
  }
  static func write(_ data: Data, to url: URL) throws {
    try data.write(to: url, options: [.atomic, .completeFileProtection])
  }
  static func hash(_ data: Data) -> String {
    SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
  }
  static func draftURL(user: String, id: String) throws -> URL {
    try directory("Unsent").appending(
      path: hash(Data((user.lowercased() + "|" + id).utf8)) + ".json")
  }
}

@MainActor final class ImageLibrary {
  private var images = [String: UIImage]()
  private var chunks = [String: Data]()
  private static let chunkSize = 2 * 1024 * 1024
  private static let maxSize = 128 * 1024 * 1024

  subscript(_ key: String) -> UIImage? { images[key] }
  private static func references(_ document: Payload) -> Set<String> {
    var result = Set<String>()
    func visit(_ layer: Payload) {
      if layer.kind == "image" {
        result.insert(layer["kind"]["data_uri"].text)
        if layer["kind"]["pdf"].exists { result.insert(layer["kind"]["pdf"].text) }
      }
      for child in layer.children { visit(child) }
    }
    for page in document.pages { visit(page) }
    return result
  }

  private static func decode(_ data: Data) throws -> UIImage {
    guard let src = CGImageSourceCreateWithData(data as CFData, nil),
      let info = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any],
      let w = info[kCGImagePropertyPixelWidth] as? Int,
      let h = info[kCGImagePropertyPixelHeight] as? Int,
      (1...8192).contains(w), (1...8192).contains(h), w * h <= 32_000_000,
      let image = UIImage(data: data)
    else { throw CanvasIssue("Choose an image under 32 megapixels and 8,192 pixels per edge.") }
    return image
  }

  private func fetch(_ hash: String, client: CanvasClient?) async throws -> Data {
    if let data = chunks[hash] { return data }
    guard hash.utf8.count == 64, hash.allSatisfy({ $0.isHexDigit }) else {
      throw CanvasIssue("Invalid image reference.")
    }
    let bytes: Data
    if let client {
      if let cached = await client.cache.read(hash) {
        chunks[hash] = cached
        return cached
      }
      bytes = try await client.send("/api/assets/" + hash)
    } else {
      bytes = try Data(contentsOf: CanvasFiles.directory("Images").appending(path: hash))
    }
    guard bytes.count <= Self.chunkSize, CanvasFiles.hash(bytes) == hash else {
      throw CanvasIssue("This image failed its integrity check.")
    }
    await client?.cache.put(bytes, for: hash)
    chunks[hash] = bytes
    return bytes
  }

  private func restore(_ ref: String, client: CanvasClient?) async throws -> String {
    guard let comma = ref.range(of: ",~") else { return ref }
    var bytes = Data()
    for part in ref[comma.upperBound...].split(separator: ".") {
      try Task.checkCancellation()
      let data = try await fetch(String(part), client: client)
      guard bytes.count + data.count < Self.maxSize else {
        throw CanvasIssue("This project is too large.")
      }
      bytes.append(data)
    }
    return String(ref[..<comma.lowerBound]) + "," + String(decoding: bytes, as: UTF8.self)
  }

  func load(document: Payload, client: CanvasClient?) async throws -> Bool {
    var changed = false
    let pending = Self.references(document).filter {
      images[$0] == nil && !$0.hasPrefix("data:application/pdf;")
    }
    if let client {
      // Fetch a shared image once, even when used on several pages. Original PDFs
      // are only needed for a portable export, not to draw their covers.
      let hashes = Set(
        pending.flatMap { key -> [String] in
          guard let marker = key.range(of: ",~") else { return [] }
          return key[marker.upperBound...].split(separator: ".").map(String.init)
        })
      try await withThrowingTaskGroup(of: Void.self) { group in
        var n = 0
        for hash in hashes where chunks[hash] == nil {
          if n >= 4 { try await group.next() }
          n += 1
          group.addTask {
            try Task.checkCancellation()
            _ = try await self.fetch(hash, client: client)
          }
        }
        try await group.waitForAll()
      }
    }
    for key in pending {
      let uri = try await restore(key, client: client)
      guard let data = Data(base64Encoded: String(uri.drop(while: { $0 != "," }).dropFirst()))
      else { throw CanvasIssue("Invalid image data.") }
      images[key] = try Self.decode(data)
      changed = true
    }
    return changed
  }

  func store(_ uri: String, client: CanvasClient?) async throws -> String {
    let pieces = uri.split(separator: ",", maxSplits: 1)
    guard pieces.count == 2,
      [
        "data:image/png;base64", "data:image/jpeg;base64", "data:image/webp;base64",
        "data:application/pdf;base64",
      ].contains(
        String(pieces[0])),
      let decoded = Data(base64Encoded: String(pieces[1]))
    else { throw CanvasIssue("Choose a project with embedded images.") }
    let isPdf = uri.hasPrefix("data:application/pdf;")
    if isPdf && (!decoded.starts(with: Data("%PDF-".utf8)) || decoded.count > 20 * 1024 * 1024) {
      throw CanvasIssue("Choose a PDF under 20 MB.")
    }
    let image = isPdf ? nil : try Self.decode(decoded)
    let bytes = Data(pieces[1].utf8)
    var refs = [String]()
    for start in stride(from: 0, to: bytes.count, by: Self.chunkSize) {
      let data = bytes.subdata(in: start..<min(start + Self.chunkSize, bytes.count))
      let hash = CanvasFiles.hash(data)
      if let client {
        _ = try await client.send(
          "/api/assets/" + hash, method: "PUT", data: data, mime: "text/plain")
        await client.cache.put(data, for: hash)
      } else {
        let url = try CanvasFiles.directory("Images").appending(path: hash)
        try CanvasFiles.write(data, to: url)
      }
      chunks[hash] = data
      refs.append(hash)
    }
    let result = String(pieces[0]) + ",~" + refs.joined(separator: ".")
    images[result] = image
    return result
  }

  func add(_ bytes: Data, client: CanvasClient?) async throws -> (ref: String, size: CGSize) {
    let image = try Self.decode(bytes)
    let size = image.size
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    let picture = UIGraphicsImageRenderer(size: size, format: format).image { _ in
      image.draw(in: CGRect(origin: .zero, size: size))
    }
    let transparent = [CGImageAlphaInfo.first, .last, .premultipliedFirst, .premultipliedLast]
      .contains(image.cgImage?.alphaInfo ?? .none)
    let data = transparent ? picture.pngData() : picture.jpegData(compressionQuality: 0.94)
    guard let data else { throw CanvasIssue("Could not prepare this image.") }
    let uri = "data:image/\(transparent ? "png":"jpeg");base64," + data.base64EncodedString()
    return try await (store(uri, client: client), size)
  }

  // Only replace image fields. An identical string in a conversation or a
  // design guide must not change when a file is imported or exported.
  private func replacing(_ doc: Payload, _ map: [String: String]) -> Payload {
    func layer(_ node: Payload) -> Fields {
      var values = node.fields
      if node.kind == "image", let new = map[node["kind"]["data_uri"].text] {
        var kind = node["kind"].fields
        kind["data_uri"] = new
        if let pdf = map[node["kind"]["pdf"].text] { kind["pdf"] = pdf }
        values["kind"] = kind
      }
      if node["children"].exists { values["children"] = node.children.map(layer) }
      return values
    }
    var result = doc.fields
    result["pages"] = doc.pages.map(layer)
    return Payload(result)
  }

  func importFile(_ bytes: Data, client: CanvasClient?) async throws -> Payload {
    guard bytes.count < Self.maxSize else { throw CanvasIssue("Choose a project under 128 MB.") }
    let doc = try Payload(data: bytes)
    let validator = ImageLibrary()
    var compact = [String: String]()
    for ref in Self.references(doc) { compact[ref] = try await validator.store(ref, client: nil) }
    let clean = try Engine.perform(replacing(doc, compact), ["type": "validate"])["document"]
    if let client {
      for ref in compact.keys { _ = try await store(ref, client: client) }
    }
    return clean
  }
  func portable(_ doc: Payload, client: CanvasClient?) async throws -> Data {
    var restored = [String: String]()
    for ref in Self.references(doc) { restored[ref] = try await restore(ref, client: client) }
    return try replacing(doc, restored).encoded()
  }
  func exportSVG(_ svg: String, doc: Payload, client: CanvasClient?) async throws -> Data {
    var result = svg
    for ref in Self.references(doc) where result.contains(ref) {
      let full = try await restore(ref, client: client)
      result = result.replacingOccurrences(of: ref, with: full)
    }
    return Data(result.utf8)
  }
}
