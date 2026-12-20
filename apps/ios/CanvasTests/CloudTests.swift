import Foundation
import Testing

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
    try await client.signOut()
  }
}
