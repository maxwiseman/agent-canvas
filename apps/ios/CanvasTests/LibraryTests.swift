import Foundation
import Testing
import UIKit

@testable import AgentCanvas

@MainActor struct LibraryTests {
  @Test func openedDatesIncludeTheDayAndTimeZone() throws {
    let head = try ProjectHead(
      Payload([
        "id": UUID().uuidString, "name": "Example",
        "updatedAt": "2026-12-19T05:49:03.123Z", "openedAt": "2026-12-20T05:49:03.123Z",
      ]))
    let opened = try #require(head.opened)
    let date = try #require(head.date)
    #expect(opened.timeIntervalSince(date) == 86400)
  }

  @Test func localRecencySurvivesRenameAndCopiesHaveIndependentFiles() throws {
    let root = URL.temporaryDirectory.appending(path: UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: root) }
    let url = root.appending(path: "One.canvas")
    let doc = try Engine.new(sample: true)
    try CanvasFiles.write(doc.encoded(), to: url)
    func current() throws -> Library.File {
      let date = try #require(
        try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
      return Library.File(id: url, name: doc.name, modified: date, opened: nil)
    }
    #expect(CanvasFiles.opened(in: root).isEmpty)
    let last = Date(timeIntervalSince1970: 1000)
    try CanvasFiles.markOpened(url, date: last)
    try CanvasFiles.change(current(), action: .rename, name: "New name")
    #expect(try Payload(data: Data(contentsOf: url)).name == "New name")
    #expect(CanvasFiles.opened(in: root)["One.canvas"] == last)
    try CanvasFiles.change(current(), action: .duplicate, name: "Copy")
    let files = try FileManager.default.contentsOfDirectory(
      at: root, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)
    #expect(files.count == 2)
    let copy = try #require(files.first { $0.lastPathComponent != url.lastPathComponent })
    #expect(try Payload(data: Data(contentsOf: copy)).name == "Copy")
    #expect(CanvasFiles.opened(in: root)[copy.lastPathComponent] == nil)
    let changed = Library.File(id: url, name: "Old", modified: .distantPast, opened: nil)
    #expect(throws: CanvasIssue.self) { try CanvasFiles.change(changed, action: .delete, name: "") }
    try CanvasFiles.change(current(), action: .delete, name: "")
    #expect(!FileManager.default.fileExists(atPath: url.path))
    #expect(FileManager.default.fileExists(atPath: copy.path))
    #expect(CanvasFiles.opened(in: root).isEmpty)
  }

  @Test func unchangedLocalPreviewsAreReusedAndEditsInvalidateThem() async throws {
    let url = URL.temporaryDirectory.appending(path: UUID().uuidString + ".canvas")
    defer { try? FileManager.default.removeItem(at: url) }
    let doc = try Engine.new(sample: true)
    try CanvasFiles.write(doc.encoded(), to: url)
    func project(_ date: Date, opened: Date?) -> BrowserProject {
      .local(Library.File(id: url, name: doc.name, modified: date, opened: opened))
    }
    let date = Date()
    let first = try await project(date, opened: nil).preview(using: nil)
    let second = try await project(date, opened: date).preview(using: nil)
    #expect(first != nil)
    #expect(first === second)
    try CanvasFiles.write(Engine.new(sample: false).encoded(), to: url)
    let after = try await project(date.addingTimeInterval(1), opened: date).preview(using: nil)
    #expect(after == nil)
  }

  @Test func importedPDFAndLogoStayPortableAndCreateAnEditableGuideRequest() async throws {
    let pdf = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 420, height: 230)).pdfData {
      context in
      for i in 1...2 {
        context.beginPage()
        NSString(string: "Page \(i)").draw(at: .init(x: 15, y: 20), withAttributes: nil)
      }
    }
    let logo = UIGraphicsImageRenderer(size: CGSize(width: 60, height: 60)).pngData { context in
      UIColor.systemRed.setFill()
      context.fill(CGRect(x: 0, y: 0, width: 60, height: 60))
    }
    let mark = try BrandAsset(data: logo, filename: "Onda Logo.png")
    let guide = try BrandAsset(data: pdf, filename: "Guide.pdf")
    #expect(guide.pages == 2)
    #expect(mark.logo && !guide.logo)
    #expect(throws: CanvasIssue.self) { try BrandAsset.validate(Array(repeating: mark, count: 9)) }
    #expect(throws: CanvasIssue.self) {
      try BrandAsset(data: Data("%PDF-1.4".utf8), filename: "Bad.pdf")
    }
    let doc = try await BrandAsset.project(
      name: "Onda", assets: [guide, mark], brief: "Preserve the mark.", client: nil)
    #expect(doc.pages.count == 2)
    #expect(doc["logos"].array.first?["variants"].array.count == 1)
    let agent = try #require(doc.agents.first)
    #expect(agent["model"]["model"].text.contains("6.3-astra"))
    let note = try #require(agent["notes"].array.first)
    #expect(note["text"].text.contains("Preserve the mark."))
    #expect(note["context"].text == "Brand assets · Guide setup")
    #expect(try await BrowserProject.image(doc) != nil)
    let file = try await ImageLibrary().portable(doc, client: nil)
    let restored = try Payload(data: file)
    let product = try #require(
      restored.pages.first?.children.first(where: { $0["collection"].text == "pdf" }))
    #expect(product.children.count == 2)
    let first = try #require(product.children.first?.children.first)
    #expect(first["kind"]["pdf"].text == "data:application/pdf;base64," + pdf.base64EncodedString())
  }

  @Test func assetCacheIsSessionScopedBoundedAndDetectsDamagedBytes() async throws {
    let root = URL.temporaryDirectory.appending(path: UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: root) }
    let a = MediaCache(token: "one", directory: root, budget: 10)
    let value = Data("image".utf8)
    let hash = CanvasFiles.hash(value)
    await a.put(value, for: hash)
    let reopened = MediaCache(token: "one", directory: root, budget: 10)
    let b = MediaCache(token: "two", directory: root)
    #expect(await reopened.read(hash) == value)
    #expect(await b.read(hash) == nil)
    await a.put(Data("wrong".utf8), for: hash)
    #expect(await a.read(hash) == nil)
    await a.put(value, for: hash)
    let large = Data("elevenbytes".utf8)
    await a.put(large, for: CanvasFiles.hash(large))
    #expect(await a.read(CanvasFiles.hash(large)) == nil)
    await a.clear()
    await a.put(value, for: hash)
    #expect(await reopened.read(hash) == nil)
  }
}
