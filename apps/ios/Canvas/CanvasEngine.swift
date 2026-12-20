import CoreGraphics
import Foundation

typealias Fields = [String: Any]

struct CanvasIssue: LocalizedError {
  let message: String
  let status: Int?
  var errorDescription: String? { message }

  init(_ message: String, status: Int? = nil) {
    self.message = message
    self.status = status
  }
}

/// The Rust engine owns the schema and validates edits. Keep all fields, including
/// those the inspector doesn't expose, when sending the document to another client.
struct Payload: Identifiable {
  let raw: Any

  init(_ raw: Any) { self.raw = raw }
  init(data: Data) throws { raw = try JSONSerialization.jsonObject(with: data) }
  func encoded() throws -> Data {
    guard JSONSerialization.isValidJSONObject(raw) else {
      throw CanvasIssue("Invalid project data.")
    }
    return try JSONSerialization.data(withJSONObject: raw)
  }
  subscript(_ key: String) -> Self { Self((raw as? Fields)?[key] ?? NSNull()) }
  var fields: Fields { raw as? Fields ?? [:] }
  var exists: Bool { !(raw is NSNull) }
  var array: [Payload] { (raw as? [Any] ?? []).map(Payload.init) }
  var int: Int { (raw as? NSNumber)?.intValue ?? 0 }
  var value: CGFloat { CGFloat((raw as? NSNumber)?.doubleValue ?? 0) }
  var bool: Bool { (raw as? NSNumber)?.boolValue ?? false }
  var text: String { raw as? String ?? "" }
  var point: CGPoint { CGPoint(x: self["x"].value, y: self["y"].value) }
  var rect: CGRect {
    CGRect(x: self["x"].value, y: self["y"].value, width: self["w"].value, height: self["h"].value)
  }
  var id: Int { self["id"].int }
  var name: String { self["name"].text }
  var children: [Payload] { self["children"].array }
  var kind: String { self["kind"]["type"].text }
  var frame: CGRect { self["bounds"].rect }
  var agents: [Payload] { self["agents"].array }
  var pages: [Payload] { self["pages"].array }
  var trainer: Bool { self["trainer"].bool }
  var local: Bool { self["model"]["provider"].text == "chatgpt" }
  var garment: Bool { ["t_shirt", "hoodie"].contains(self["product"].text) }
}

extension CGRect {
  var fields: Fields { ["x": minX, "y": minY, "w": width, "h": height] }
  var centerPoint: CGPoint { .init(x: midX, y: midY) }
  func shifted(_ by: CGPoint) -> CGRect { offsetBy(dx: by.x, dy: by.y) }
}
extension CGPoint {
  var fields: Fields { ["x": x, "y": y] }
  static func + (lhs: CGPoint, rhs: CGPoint) -> CGPoint {
    .init(x: lhs.x + rhs.x, y: lhs.y + rhs.y)
  }
  static func - (lhs: CGPoint, rhs: CGPoint) -> CGPoint {
    .init(x: lhs.x - rhs.x, y: lhs.y - rhs.y)
  }
  func distance(to other: CGPoint) -> CGFloat { hypot(x - other.x, y - other.y) }
}

enum Engine {
  /// The bridge borrows Rust memory for one synchronous call. No suspension
  /// or subsequent engine access is allowed before the output copy.
  static func perform(_ document: Payload?, _ action: Fields) throws -> Payload {
    let wire: Fields = ["document": document?.raw ?? NSNull(), "action": action]
    let input = try Payload(wire).encoded()
    guard let bytes = ac_reserve(input.count) else {
      throw CanvasIssue("This edit exceeds the canvas size limit.")
    }
    input.copyBytes(to: bytes, count: input.count)
    guard let output = ac_execute() else { throw CanvasIssue("Could not render the project.") }
    let result = try Payload(data: Data(bytes: output, count: ac_count()))
    if result["error"].exists { throw CanvasIssue(result["error"].text) }
    return result
  }

  static func new(sample: Bool) throws -> Payload {
    try perform(nil, ["type": "new", "sample": sample])["document"]
  }

  static func update(_ doc: Payload, page: Int, selection: [Int], commands: [Fields]) throws
    -> Payload
  {
    try perform(
      doc, ["type": "studio", "page": page, "selection": selection, "commands": commands])
  }

  static func changes(from base: Payload, to doc: Payload) throws -> Payload {
    try perform(base, ["type": "diff", "updated": doc.raw])["changes"]
  }

  static func applying(_ changes: Payload, to doc: Payload) throws -> Payload {
    if changes.array.isEmpty { return doc }
    return try perform(doc, ["type": "apply", "changes": changes.raw])["document"]
  }

  static func rebase(_ doc: Payload, from base: Payload, onto head: Payload) throws -> Payload {
    try applying(changes(from: base, to: doc), to: head)
  }

  static func set(_ id: Int, _ field: String, _ value: Any) -> Fields {
    ["op": "set", "id": id, "property": ["field": field, "value": value]]
  }

  static func apply(_ operation: String, _ fields: Fields) -> Fields {
    ["op": "apply", "edit": fields.merging(["op": operation]) { _, op in op }]
  }
}

struct Item: Identifiable {
  let node: Payload
  let parent: Int?
  let page: Int
  let world: CGRect
  let locked: Bool
  var id: Int { node.id }
  var name: String { node.name }
}

struct Board {
  let doc: Payload
  let page: Payload
  let view: Payload
  let items: [Int: Item]
  let palette: [Int: Int]

  init(_ doc: Payload, page requested: Int? = nil) throws {
    guard let page = doc.pages.first(where: { $0.id == requested }) ?? doc.pages.first else {
      throw CanvasIssue("This project has no pages.")
    }
    self.doc = doc
    self.page = page
    self.view = try Engine.perform(doc, ["type": "view", "page": page.id])
    var index = [Int: Item]()
    func visit(_ node: Payload, parent: Int?, page: Int, origin: CGPoint, locked: Bool) {
      let bounds = node.frame.shifted(origin)
      let blocked = locked || node["locked"].bool || node["hidden"].bool
      index[node.id] = Item(node: node, parent: parent, page: page, world: bounds, locked: blocked)
      for child in node.children {
        visit(child, parent: node.id, page: page, origin: bounds.origin, locked: blocked)
      }
    }
    for root in doc.pages { visit(root, parent: nil, page: root.id, origin: .zero, locked: false) }
    items = index
    palette = Dictionary(
      doc["swatches"].array.map { ($0.id, $0["rgb"].int) }, uniquingKeysWith: { a, _ in a })
  }
  var bounds: CGRect? { view["bounds"].exists ? view["bounds"].rect : nil }
  func rgb(_ ink: Payload) -> Int {
    if ink["swatch"].exists { return palette[ink["swatch"].int] ?? 0 }
    return ink["rgb"].int
  }
  func hit(_ point: CGPoint, tolerance: CGFloat, deep: Bool = false) throws -> Int? {
    let data = try Engine.perform(
      doc,
      ["type": "hit", "page": page.id, "point": point.fields, "tolerance": tolerance, "deep": deep])
    return data["id"].exists ? data["id"].int : nil
  }
}
