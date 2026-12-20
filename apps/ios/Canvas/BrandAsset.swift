import Foundation
import ImageIO
import PDFKit
import UIKit

/// Keep picked assets in memory until the user chooses where to create the
/// project. PDFs use a first-page image for the canvas and retain all pages.
struct BrandAsset: Identifiable {
  let id = UUID()
  let name: String
  let thumbnail: UIImage
  let image: Data
  let pdf: Data?
  let pages: Int
  var logo: Bool

  init(url: URL) throws {
    let access = url.startAccessingSecurityScopedResource()
    defer { if access { url.stopAccessingSecurityScopedResource() } }
    let info = try url.resourceValues(forKeys: [.fileSizeKey])
    guard let count = info.fileSize, count < 32 * 1024 * 1024 else {
      throw CanvasIssue("Use files under 32 MB each.")
    }
    try self.init(data: Data(contentsOf: url), filename: url.lastPathComponent)
  }

  init(data: Data, filename: String) throws {
    let isPDF = data.starts(with: Data("%PDF-".utf8))
    name = isPDF ? filename : (filename as NSString).deletingPathExtension
    guard data.count <= 32 * 1024 * 1024 else { throw CanvasIssue("Choose images under 32 MB.") }
    let source: UIImage
    if isPDF {
      guard data.count <= 20 * 1024 * 1024 else { throw CanvasIssue("Choose a PDF under 20 MB.") }
      guard let file = PDFDocument(data: data), !file.isLocked, let first = file.page(at: 0) else {
        throw CanvasIssue("Choose a readable PDF without a password.")
      }
      pdf = data
      pages = file.pageCount
      source = first.thumbnail(of: CGSize(width: 1280, height: 1280), for: .cropBox)
    } else {
      let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: 4096,
      ]
      guard let decoder = CGImageSourceCreateWithData(data as CFData, nil),
        let picture = CGImageSourceCreateThumbnailAtIndex(decoder, 0, options as CFDictionary)
      else {
        throw CanvasIssue("Choose a readable image or PDF.")
      }
      source = UIImage(cgImage: picture)
      pages = 0
      pdf = nil
    }
    guard source.size.width > 0, source.size.height > 0 else { throw CanvasIssue("Empty artwork.") }
    let transparent = [CGImageAlphaInfo.first, .last, .premultipliedFirst, .premultipliedLast]
      .contains(source.cgImage?.alphaInfo ?? .none)
    guard
      let encoded = (transparent || isPDF)
        ? source.pngData() : source.jpegData(compressionQuality: 0.96)
    else {
      throw CanvasIssue("Cannot prepare the image.")
    }
    image = encoded
    logo =
      !isPDF
      && (name.localizedCaseInsensitiveContains("logo")
        || name.localizedCaseInsensitiveContains("wordmark"))
    let scale = min(1, 150 / max(source.size.width, source.size.height))
    let size = CGSize(width: source.size.width * scale, height: source.size.height * scale)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    thumbnail = UIGraphicsImageRenderer(size: size, format: format).image { _ in
      source.draw(in: CGRect(origin: .zero, size: size))
    }
  }

  static func validate(_ items: [Self]) throws {
    guard items.count <= 8 else { throw CanvasIssue("Choose up to eight assets.") }
    let pdf = items.reduce(0) { $0 + ($1.pdf?.count ?? 0) }
    guard pdf <= 20 * 1024 * 1024 else { throw CanvasIssue("Keep all PDFs together under 20 MB.") }
    let total = items.reduce(pdf) { $0 + $1.image.count }
    guard total <= 84 * 1024 * 1024 else { throw CanvasIssue("Choose smaller reference files.") }
  }

  @MainActor static func project(name: String, assets: [Self], brief: String, client: CanvasClient?)
    async throws -> Payload
  {
    try validate(assets)
    guard !assets.isEmpty, brief.unicodeScalars.count <= 6000 else {
      throw CanvasIssue("Add a reference and keep the brief under 6,000 characters.")
    }
    let media = ImageLibrary()
    var items = [Fields]()
    for asset in assets {
      try Task.checkCancellation()
      guard let source = CGImageSourceCreateWithData(asset.image as CFData, nil),
        let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
        let width = info[kCGImagePropertyPixelWidth] as? Int,
        let height = info[kCGImagePropertyPixelHeight] as? Int
      else {
        throw CanvasIssue("Unable to read image dimensions.")
      }
      let kind = asset.image.first == 0x89 ? "png" : "jpeg"
      let ref = try await media.store(
        "data:image/\(kind);base64," + asset.image.base64EncodedString(), client: client)
      var item: Fields = [
        "name": asset.name, "data_uri": ref, "width": width, "height": height, "logo": asset.logo,
      ]
      if let pdf = asset.pdf {
        item["pdf"] = try await media.store(
          "data:application/pdf;base64," + pdf.base64EncodedString(), client: client)
      }
      items.append(item)
    }
    return try Engine.perform(
      nil, ["type": "brand", "name": name, "assets": items, "brief": brief])["document"]
  }
}
