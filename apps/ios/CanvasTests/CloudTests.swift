import Foundation
import Testing
import UIKit

@testable import AgentCanvas

/// Run from the opt-in API harness. It owns account creation and cleanup.
/// Only a random test user's short-lived credentials reach this process.
@MainActor
struct CloudTests {
  private func waitUntil(_ description: String, _ test: () -> Bool) async throws {
    for _ in 0..<150 {
      if test() { return }
      try await Task.sleep(for: .milliseconds(100))
    }
    throw CanvasIssue("Timed out waiting for \(description).")
  }

  @Test(.enabled(if: ProcessInfo.processInfo.environment["AC_TEST_EMAIL"] != nil))
  func syncTwoViews() async throws {
    let input = ProcessInfo.processInfo.environment
    guard let email = input["AC_TEST_EMAIL"], email.hasPrefix("ac-test-"),
      email.hasSuffix("@example.com"),
      let password = input["AC_TEST_PASSWORD"]
    else { throw CanvasIssue("Expected a temporary test account.") }
    let client = try await CanvasClient.connect(email: email, password: password, invite: nil)
    let original = try Engine.new(sample: true)
    let head = try await ProjectHead(client.create(original))
    let all = try await client.projects()
    #expect(all.contains(where: { $0.id == head.id }))
    #expect(all.first(where: { $0.id == head.id })?.opened == nil)
    #expect(try await BrowserProject.cloud(head).preview(using: client) != nil)
    let afterPreview = try await client.projects()
    #expect(afterPreview.first(where: { $0.id == head.id })?.opened == nil)
    try await client.markOpened(head)
    let opened = try await client.projects()
    #expect(opened.first(where: { $0.id == head.id })?.opened != nil)
    try await client.change(head, action: .duplicate, name: "Test copy")
    let copies = try await client.projects()
    let copy = try #require(copies.first { $0.name == "Test copy" })
    try await client.change(copy, action: .rename, name: "Renamed copy")
    let renamed = try await client.projects()
    let target = try #require(renamed.first { $0.id == copy.id && $0.name == "Renamed copy" })
    try await client.change(target, action: .delete, name: "")
    let remaining = try await client.projects()
    #expect(!remaining.contains(where: { $0.id == copy.id }))
    let remote = try await client.json("/api/projects/" + head.id)
    let first = try Studio(remote["document"])
    let second = try Studio(remote["document"])
    let a = try ProjectRoom(client: client, remote: remote, editor: first, restore: false)
    let b = try ProjectRoom(client: client, remote: remote, editor: second, restore: false)
    first.room = a
    second.room = b
    defer {
      a.stop(discardDraft: true)
      b.stop(discardDraft: true)
    }
    a.resume()
    b.resume()
    try await waitUntil("two live clients") { a.live && b.live }
    #expect(first.edit(["op": "name", "name": "On iPhone"]) != nil)
    try await a.flush()
    try await waitUntil("WebSocket delivery") {
      b.revision == a.revision && second.doc.name == "On iPhone"
    }
    b.pause()
    #expect(!b.live)
    first.addProduct("story")
    try await a.flush()
    #expect(a.revision == b.revision + 1)
    b.resume()
    try await waitUntil("replay") { b.live && b.revision == a.revision }
    #expect(second.board.page.children.filter { $0["product"].text == "story" }.count == 1)
    let agent = try #require(second.doc.agents.first)
    #expect(
      second.edit([
        "op": "prompt", "agent": agent.id, "text": "Check the type",
        "point": CGPoint(x: 25, y: 30).fields,
      ]) != nil)
    try await b.flush()
    try await waitUntil("pinned note") {
      a.revision == b.revision
        && first.doc.agents.first?["notes"].array.last?["text"].text == "Check the type"
    }
    let saved = try await client.json(a.path)
    #expect(try Engine.changes(from: first.doc, to: saved["document"]).array.isEmpty)
    #expect(try Engine.changes(from: second.doc, to: saved["document"]).array.isEmpty)
    a.stop(discardDraft: true)
    b.stop(discardDraft: true)
    try await verifyBrandMedia(client)
  }

  private func verifyBrandMedia(_ client: CanvasClient) async throws {
    let pdf = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 160, height: 90)).pdfData {
      context in
      for page in 1...2 {
        context.beginPage()
        NSString(string: "Test \(page)").draw(at: .init(x: 12, y: 12), withAttributes: nil)
      }
    }
    let guide = try BrandAsset(data: pdf, filename: "Sample.pdf")
    let imported = try await BrandAsset.project(
      name: "PDF preview", assets: [guide], brief: "", client: client)
    let head = try await ProjectHead(client.create(imported))
    let cover = CanvasFiles.hash(guide.image.base64EncodedData())
    let source = CanvasFiles.hash(pdf.base64EncodedData())
    #expect(await client.cache.read(cover) != nil)
    #expect(await client.cache.read(source) != nil)
    // Simulate a cold device. Browsing a PDF project needs only its cover.
    await client.cache.clear()
    let fresh = CanvasClient(client.login)
    let doc = try await fresh.json("/api/projects/" + head.id)["document"]
    let media = ImageLibrary()
    #expect(try await media.load(document: doc, client: fresh))
    #expect(await fresh.cache.read(cover) != nil)
    #expect(await fresh.cache.read(source) == nil)
    let reopened = CanvasClient(client.login)
    #expect(await reopened.cache.read(cover) == guide.image.base64EncodedData())
    let portable = try await ImageLibrary().portable(doc, client: reopened)
    let page = try #require(
      try Payload(data: portable).pages.first?.children.first?.children.first?.children.first)
    #expect(page["kind"]["pdf"].text == "data:application/pdf;base64," + pdf.base64EncodedString())
    #expect(await reopened.cache.read(source) == pdf.base64EncodedData())
    try await reopened.change(head, action: .delete, name: "")
    try await reopened.signOut()
    #expect(await MediaCache(token: client.login.token).read(cover) == nil)
  }
}
