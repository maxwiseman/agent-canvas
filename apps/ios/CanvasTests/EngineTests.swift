import Foundation
import Testing
import UIKit

@testable import AgentCanvas

@MainActor
struct EngineTests {
  private func example() throws -> Studio { try Studio(Engine.new(sample: true)) }
  private func empty() throws -> Studio { try Studio(Engine.new(sample: false)) }

  @Test func cameraKeepsContentUnderThePinchAndFitsEachPane() {
    for screen in [
      CGSize(width: 320, height: 568), CGSize(width: 402, height: 874),
      CGSize(width: 626, height: 806), CGSize(width: 344, height: 703),
      CGSize(width: 762, height: 340),
    ] {
      let box = CGRect(x: 200, y: -360, width: 1200, height: 1800)
      var camera = Camera()
      camera.fit(box, in: screen)
      #expect(CGRect(origin: .zero, size: screen).contains(camera.screen(box)))
      let before = CGPoint(x: 165, y: 278)
      let art = camera.world(before)
      let after = CGPoint(x: 180, y: 256)
      camera.focus(at: before, to: 1.67, movingTo: after)
      #expect(camera.screen(art).distance(to: after) < 0.00001)
      camera.resized(to: CGSize(width: screen.width + 50, height: screen.height - 36))
      #expect(camera.screen(art).distance(to: after + CGPoint(x: 25, y: -18)) < 0.00001)
    }
  }

  @Test func drawAndRenderPresets() throws {
    let s = try empty()
    for preset in ProductPreset.all {
      s.addProduct(preset.id)
      let current = try #require(s.primary?.node)
      #expect(current["product"].text == preset.id)
      let art = try ScenePainter().render(s, selection: s.selection, scale: 0.1)
      #expect(art.size.width == ceil(current.frame.width * 0.1))
      let svg = try Engine.perform(
        s.doc, ["type": "export", "page": s.pageID, "selection": s.selection, "scale": 1])
      #expect(svg["svg"].text.contains("<svg"))
      #expect(s.error == nil)
    }
  }

  @Test func toolsAndUndoRedo() async throws {
    let s = try empty()
    let scene = try #require(
      UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
    let window = UIWindow(windowScene: scene)
    let controller = UIViewController()
    let stage = StageView(studio: s, chrome: CanvasChrome(upper: 0, lower: 0))
    window.rootViewController = controller
    controller.view.addSubview(stage)
    stage.frame = controller.view.bounds
    window.isHidden = false
    defer {
      stage.detach()
      window.isHidden = true
    }
    stage.sync()
    stage.layoutIfNeeded()

    func waitFor(_ condition: () -> Bool) async throws {
      for _ in 0..<150 {
        if condition() { return }
        try await Task.sleep(for: .milliseconds(20))
      }
      try #require(condition())
    }
    let a = CGPoint(x: 83, y: 180)
    let b = CGPoint(x: 206, y: 265)
    func draw(_ p: CGPoint, _ q: CGPoint, taps: UInt32 = 1, pencil: Bool = false) {
      stage.stroke(.down, from: p, at: p, taps: taps, stylus: pencil)
      stage.stroke(.move, from: p, at: q, taps: taps, stylus: pencil)
      stage.stroke(.up, from: p, at: q, taps: taps, stylus: pencil)
    }
    for tool in Tool.shapes + [.frame, .pen, .pencil, .move, .text] {
      let before = s.generation
      s.tool = tool
      stage.sync()
      if tool == .pen {
        draw(a, a)
        draw(b, b)
        draw(b, b, taps: 2)
      } else {
        draw(a, b, pencil: tool == .move)
      }
      try await waitFor { s.generation > before }
      #expect(s.error == nil)
      #expect(s.generation == before + 1)
      if tool == .text { #expect(stage.editing) }
      let drawn = try #require(s.primary?.id)
      s.history()
      #expect(s.board.items[drawn] == nil)
      s.history(redo: true)
      #expect(s.board.items[drawn] != nil)
      s.history()
      stage.sync()
    }
    s.tool = .rectangle
    stage.sync()
    stage.stroke(.down, from: a, at: a)
    stage.stroke(.move, from: a, at: b)
    stage.stroke(.cancel, from: a, at: b)
    s.tool = .comment
    stage.sync()
    draw(a, a)
    try await waitFor { s.sheet == .comment }
    #expect(!s.canUndo)
  }

  @Test func brandChecksAreAdvisoryAndExceptionsArePerLayer() throws {
    let s = try example()
    let check: Fields = ["kind": "minimum_text", "px": 180]
    let spec: Fields = ["check": check, "severity": "warning", "rationale": "Legibility"]
    #expect(s.apply("add_rule", ["spec": spec]))
    let rule = try #require(s.doc["rules"].array.last)
    s.lint()
    let report = try #require(s.checks.first { $0["rule"].int == rule.id })
    let first = try #require(report["examples"].array.first)
    let id = first["layer"].int
    #expect(s.apply("ignore_here", ["rule": rule.id, "layer": id, "reason": "Caption"]))
    s.lint()
    #expect(s.checks.first { $0["rule"].int == rule.id }?["issues"].int == report["issues"].int - 1)
    #expect(s.edit(["op": "name", "name": "Working"]) != nil)
    #expect(s.doc.name == "Working")
    #expect(s.apply("restore_check", ["rule": rule.id, "layer": id]))
    s.lint()
    #expect(s.checks.first { $0["rule"].int == rule.id }?["issues"].int == report["issues"].int)
  }
  @Test func referenceCommentsAndModels() throws {
    let s = try example()
    let agent = try #require(s.doc.agents.first)
    let page = s.board.page.id
    s.openAgent(agent.id)
    s.drafts[agent.id] = "Draft"
    s.reference(page)
    #expect(s.chat == agent.id && s.selection.isEmpty)
    let poster = try #require(s.board.page.children.first { $0["product"].text == "poster" })
    s.reference(poster.id)
    #expect(s.drafts[agent.id] == "Draft")
    let models = try Engine.perform(nil, ["type": "models"])["models"].array
    let next = try #require(models.dropFirst().first { !$0["legacy"].bool })
    let model = ["provider": "cloud", "model": next["id"].text]
    #expect(s.edit(["op": "configure", "agent": agent.id, "trainer": true, "model": model]) != nil)
    #expect(s.currentAgent?.trainer == true)
    #expect(s.currentAgent?["model"]["model"].text == next["id"].text)
    #expect(s.post("More breathing room", to: agent.id, on: poster.frame.centerPoint))
    let note = try #require(s.currentAgent?["notes"].array.last)
    #expect(note["feedback"].bool)
    #expect(note["pin"]["anchor"]["page"].int == page)
    s.visitPin(note, agent: agent.id)
    #expect(s.selectedThread?.note["text"].text == "More breathing room")
    #expect(s.post("Around the logo", to: agent.id, reply: true))
    let pin = try #require(s.selectedThread?.note["pin"])
    #expect(pin["replies"].array.last?["text"].text == "Around the logo")
    #expect(s.apply("resolve_comment", ["id": pin.id, "resolved": true]))
    #expect(s.selectedThread?.note["pin"]["resolved"].bool == true)
  }

  @Test func commentUsesLastConversationAndKeepsThreadOwner() throws {
    let s = try example()
    let a = try #require(s.doc.agents.first?.id)
    let b = try #require(s.addAgent(trainer: false))
    s.openAgent(a, float: true)
    s.openAgent(nil)
    s.at(.zero)
    #expect(s.pin.agent == a)
    #expect(s.post("Review the logo", to: b, on: .zero))
    s.closeTab(b)
    s.at(.zero)
    #expect(s.pin.agent == b)
    let note = try #require(s.doc.agents.first(where: { $0.id == b })?["notes"].array.first)
    s.openAgent(a)
    s.visitPin(note, agent: b)
    #expect(s.selectedThread?.agent.id == b)
    #expect(s.post("Use blue", to: a, reply: true))
    #expect(s.selectedThread?.note["pin"]["replies"].array.last?["text"].text == "Use blue")
    #expect(s.lastAgent?.id == b)
    let blank = try empty()
    blank.at(.zero)
    #expect(blank.pin.agent == blank.doc.agents.first?.id)
    var fields = blank.doc.fields
    fields["agents"] = [Fields]()
    let imported = try Studio(Payload(fields))
    imported.at(.zero)
    #expect(imported.pin.agent == nil)
    #expect(imported.post("First pin", to: nil, on: .zero))
    #expect(imported.doc.agents.count == 1)
    #expect(imported.lastAgent?.id == imported.doc.agents.first?.id)
  }

  @Test func duplicateAgentStreamIsIgnored() {
    var stream = StreamPreview()
    let text = Payload(["type": "text-delta", "delta": "Hello"])
    stream.append(sequence: 0, chunk: text)
    stream.append(sequence: 0, chunk: text)
    #expect(stream.text == "Hello")
    stream.append(
      sequence: 1,
      chunk: Payload(
        ["type": "data-activity", "data": ["phase": "starting", "reset": true]] as Fields))
    #expect(stream.text.isEmpty)
  }

  @Test func toolCallsReplayWithoutDuplicationAndCanBeContinued() {
    var stream = StreamPreview()
    func activity(_ seq: Int, _ data: Fields) {
      stream.append(
        sequence: seq, chunk: Payload(["type": "data-activity", "data": data] as Fields))
    }
    let open: Fields = ["index": 0, "item": ["tool": "inspect_canvas", "status": "running"]]
    activity(0, open)
    activity(1, ["index": 0, "item": ["tool": "inspect_canvas", "status": "complete"]])
    activity(0, open)
    activity(2, ["index": 1, "item": ["tool": "edit_layers", "status": "running"]])
    #expect(stream.trace.count == 2)
    activity(3, ["reset": true, "traceLength": 1])
    #expect(stream.trace.map { $0["status"].text } == ["complete"])
    let paused = Payload(["pause": ["reason": "budget"]])
    #expect(paused.canContinue)
    #expect(paused.pauseCaption?.contains("$1") == true)
    #expect(!Payload(["answer": "Completed"]).canContinue)
    #expect(
      Payload(["answer": "I kept the edits so far. I reached the run limit before finishing."])
        .canContinue)
  }

  @Test func logoVariantsStayLinked() throws {
    let s = try example()
    let family = try #require(s.doc["logos"].array.first)
    let variants = family["variants"].array
    let first = try #require(variants.first)
    let next = try #require(variants.dropFirst().first)
    s.place(first["source"].int)
    let item = try #require(s.primary)
    #expect(item.node.kind == "instance")
    #expect(s.edit(["op": "switch_logo", "id": item.id, "source": next["source"].int]) != nil)
    #expect(s.primary?.node["kind"]["source"].int == next["source"].int)
    #expect(ScenePainter().thumbnail(s, source: first["source"].int) != nil)
  }

  @Test func isolatedMediaAndRoundTrip() async throws {
    let s = try empty()
    let photo = UIGraphicsImageRenderer(size: CGSize(width: 96, height: 64)).image { c in
      UIColor.systemTeal.setFill()
      c.fill(CGRect(x: 0, y: 0, width: 96, height: 64))
    }
    try await s.insertPhoto(try #require(photo.pngData()))
    #expect(s.primary?.node.kind == "image")
    let data = try await s.media.portable(s.doc, client: nil)
    let fresh = try await ImageLibrary().importFile(data, client: nil)
    let reopened = try Studio(fresh)
    _ = try await reopened.media.load(document: reopened.doc, client: nil)
    let image = try ScenePainter().render(reopened, selection: [])
    #expect(image.size.width > 0)
    #expect(image.size.height > 0)
  }
}
@MainActor struct DockTests {
  @Test func controlsFitWithoutCrowdingTheTools() {
    for width in stride(from: 280, through: 1366, by: 2) {
      for panels in 0...2 {
        let available = CGFloat(width) - 2 * DockLayout.edge
        let layout = DockLayout(width: CGFloat(width), panels: panels)
        let gaps = DockLayout.gap * CGFloat(panels == 0 ? 1 : 2)
        let ends = layout.zoomWidth + layout.panelWidth
        if layout.inline {
          #expect(layout.stripWidth + gaps + ends <= available + 0.01)
          #expect(layout.rowHeight == layout.button + 10)
          #expect(layout.reserved == DockLayout.edge + layout.rowHeight)
        } else {
          #expect(layout.stripWidth <= available + 0.01)
          #expect(ends + DockLayout.gap <= layout.stripWidth)
          #expect(
            layout.reserved == layout.button + 10 + DockLayout.gap + layout.rowHeight
              + DockLayout.edge)
        }
        if panels == 2 { #expect(layout.panelWidth == layout.zoomWidth) }
      }
    }
  }

  @Test func coverAndFoldFitAroundVisibleControls() {
    let art = CGRect(x: 0, y: 0, width: 720, height: 1020)
    for (width, height, panels, inline) in [
      (382, 644, 2, false), (457, 635, 0, true), (669, 373, 0, true), (669, 835, 2, true),
      (593, 432, 2, true), (393, 740, 2, false), (320, 470, 2, false),
    ] {
      let safe = CGRect(x: 0, y: 34, width: width, height: height)
      let layout = DockLayout(width: safe.width, panels: panels)
      #expect(layout.inline == inline)
      let chrome = CanvasChrome(upper: 56, lower: layout.reserved)
      var camera = Camera()
      camera.fit(art, in: safe.size, viewport: chrome.viewport(in: safe))
      let frame = camera.screen(art)
      #expect(frame.minY - 24 >= safe.minY + chrome.upper)
      #expect(frame.maxY + 32 <= safe.maxY - chrome.lower)
      #expect(abs(frame.midX - safe.midX) < 0.001)
    }
  }
}
