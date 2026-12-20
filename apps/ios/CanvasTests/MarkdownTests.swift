import Foundation
import Testing

@testable import AgentCanvas

@MainActor
struct MarkdownTests {
  @Test func repliesUseNativeFormatting() throws {
    let blocks = try Engine.perform(
      nil,
      [
        "type": "markdown",
        "text": "## Type\n\nUse **Ink** for [headings](https://example.org) and `labels`.",
      ])["blocks"].array
    #expect(blocks[0]["heading"].int == 2)
    let rich = ChatMarkdown.inline(blocks[1]["runs"].array)
    #expect(String(rich.characters) == "Use Ink for headings and labels.")
    #expect(rich.runs.contains(where: { $0.link?.host == "example.org" }))
    #expect(
      rich.runs.contains(where: {
        $0.inlinePresentationIntent?.contains(.stronglyEmphasized) == true
      }))
  }
}
