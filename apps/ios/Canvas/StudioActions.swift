import SwiftUI

struct ProductPreset: Identifiable {
  let id: String
  let name: String
  let size: String
  let icon: String
  init(_ id: String, _ name: String, _ size: String, _ icon: String) {
    self.id = id
    self.name = name
    self.size = size
    self.icon = icon
  }
  static let all = [
    Self("poster", "Poster", "1200 × 1800", "rectangle.portrait"),
    Self("social", "Social post", "1080 × 1080", "square"),
    Self("story", "Story", "1080 × 1920", "rectangle.portrait.on.rectangle.portrait"),
    Self("website", "Website", "1440 × 1024", "macwindow"),
    Self("mobile", "Mobile", "393 × 852", "iphone"),
    Self("t_shirt", "T-shirt", "1200 × 1200", "tshirt"),
    Self("hoodie", "Hoodie", "1200 × 1200", "figure.arms.open"),
    Self("brochure", "Brochure", "1650 × 1275", "book"),
    Self("pass", "Pass", "900 × 450", "ticket"),
  ]
}

extension Studio {
  func openAgent(_ id: Int?, float: Bool = false) {
    activity()
    if let id, !tabs.contains(id) { tabs.append(id) }
    if let id { recentAgent = id }
    chat = id
    floating = float && id != nil
    sheet = nil
  }
  func closeTab(_ id: Int) {
    tabs.removeAll { $0 == id }
    if chat == id { openAgent(nil) }
  }
  @discardableResult
  func addAgent(trainer: Bool, open: Bool = true) -> Int? {
    let options = trainer ? ["Scout", "Echo", "Rae"] : ["Pip", "Ivy", "Kit", "Milo", "Otto"]
    let name =
      options.first { candidate in !doc.agents.contains(where: { $0.name == candidate }) }
      ?? "Agent \(doc.agents.count+1)"
    guard
      let result = edit([
        "op": "agent", "name": name, "avatar": Int.random(in: 0...4_294_967_295),
        "trainer": trainer,
      ])
    else { return nil }
    let id = result["agent"].int
    if open { openAgent(id) }
    return id
  }
  func at(_ point: CGPoint, thread: Int? = nil, agent: Int? = nil) {
    pin = PinTarget(point: point, thread: thread, agent: agent ?? lastAgent?.id)
    if let owner = selectedThread?.agent { recentAgent = owner.id }
    sheet = .comment
  }
  func visitPin(_ note: Payload, agent: Int) {
    let anchor = note["pin"]["anchor"]
    let id = note["pin"].id
    guard doc.pages.contains(where: { $0.id == anchor["page"].int }) else { return }
    openAgent(nil)
    go(anchor["page"].int, selecting: anchor["layer"].int)
    let point =
      board.view["pins"].array.first { $0.id == id }?["point"].point ?? anchor["point"].point
    showPins = true
    at(point, thread: id, agent: agent)
  }
  var selectedThread: (agent: Payload, note: Payload, index: Int)? {
    guard let id = pin.thread else { return nil }
    for agent in doc.agents {
      for (index, note) in agent["notes"].array.enumerated() where note["pin"].id == id {
        return (agent, note, index)
      }
    }
    return nil
  }
  @discardableResult
  func post(_ text: String, to agentID: Int?, on point: CGPoint? = nil, reply: Bool = false) -> Bool
  {
    let content = text.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !content.isEmpty else { return false }
    let id: Int
    let index: Int
    if reply {
      guard let thread = selectedThread, let pinID = pin.thread,
        edit(["op": "reply", "id": pinID, "text": content]) != nil
      else { return false }
      id = thread.agent.id
      index = thread.index
    } else {
      guard let target = agentID ?? addAgent(trainer: false, open: false) else { return false }
      var command: Fields = ["op": "prompt", "agent": target, "text": content]
      if let point { command["point"] = point.fields }
      guard let result = edit(command) else { return false }
      id = target
      index = result["note"].int
    }
    recentAgent = id
    let agent = doc.agents.first { $0.id == id }
    if point != nil || reply {
      tool = .move
      showPins = true
      sheet = nil
      if !tabs.contains(id) { tabs.append(id) }
      if room != nil && agent?.local == false { openAgent(id, float: true) }
    }
    if let room, agent?.local == false { room.run(id, index: index) }
    if agent?.local == true { notice("Open this chat on Mac to run your ChatGPT model.") }
    return true
  }

  func place(_ source: Int) {
    let container: Int
    if let main = primary, ["frame", "section"].contains(main.node.kind) {
      container = main.id
    } else {
      container = primary?.parent ?? pageID
    }
    let rect = container == pageID ? board.bounds : board.items[container]?.world
    let middle = rect?.centerPoint ?? .zero
    let width = min(board.items[source]?.world.width ?? 200, (rect?.width ?? 1000) * 0.5)
    if edit([
      "op": "place", "source": source, "parent": container, "center": middle.fields, "width": width,
    ]) != nil {
      sheet = nil
      tool = .move
    }
  }
  func addProduct(_ product: String) {
    if edit(["op": "add_product", "product": product]) != nil {
      openAgent(nil)
      tool = .move
      fit(selected: true)
    }
  }
  func create(_ tool: Tool, from start: CGPoint, to end: CGPoint, points: [CGPoint]) {
    if tool == .comment {
      at(start)
      return
    }
    if tool.drawsPath {
      guard points.count > 1 else { return }
      let closed = tool == .pen && start.distance(to: end) * zoom < 12
      let path =
        points.count > 2048
        ? stride(from: 0, to: points.count, by: Int(ceil(Double(points.count) / 2048))).map {
          points[$0]
        } : points
      if edit(["op": "path", "points": path.map(\.fields), "closed": closed]) != nil && tool == .pen
      {
        self.tool = .move
      }
      return
    }
    let reverse = (end.x - start.x) * (end.y - start.y) < 0
    var rect = CGRect(
      x: min(start.x, end.x), y: min(start.y, end.y), width: max(1, abs(start.x - end.x)),
      height: max(1, abs(start.y - end.y)))
    if start.distance(to: end) * zoom < 5 {
      let size =
        tool == .text
        ? CGSize(width: 275, height: 60)
        : (tool == .frame ? CGSize(width: 360, height: 540) : CGSize(width: 110, height: 110))
      rect = CGRect(origin: start, size: size)
    }
    guard edit(["op": "draw", "kind": tool.kind(backward: reverse), "bounds": rect.fields]) != nil
    else { return }
    self.tool = .move
    if tool == .text { sheet = .text }
  }
}
