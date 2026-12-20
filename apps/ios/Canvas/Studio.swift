import Foundation
import Observation
import SwiftUI

enum Tool: String, CaseIterable, Identifiable {
  case move, frame, rectangle, ellipse, polygon, star, line, arrow, pen, pencil, text, hand, comment
  var id: Self { self }
  var title: String { rawValue.capitalized }
  var symbol: String {
    switch self {
    case .move: "cursorarrow"
    case .frame: "number"
    case .rectangle: "rectangle"
    case .ellipse: "circle"
    case .polygon: "triangle"
    case .star: "star"
    case .line: "line.diagonal"
    case .arrow: "arrow.up.right"
    case .pen: "pencil.tip"
    case .pencil: "pencil"
    case .text: "textformat"
    case .hand: "hand.raised"
    case .comment: "bubble.left"
    }
  }
  var drawsPath: Bool { self == .pencil || self == .pen }
  static let shapes: [Self] = [.rectangle, .ellipse, .polygon, .star, .line, .arrow]
  func kind(backward: Bool) -> Fields {
    switch self {
    case .line, .arrow: return ["type": "line", "reverse": backward, "arrow": self == .arrow]
    case .star: return ["type": "polygon", "sides": 5, "inner": 0.48]
    case .polygon: return ["type": "polygon", "sides": 3]
    case .text:
      return [
        "type": "text", "text": "Text", "family": "Helvetica Neue", "size": 42, "weight": 500,
        "italic": false, "tracking": 0, "line_height": 1.2, "align": "start",
      ]
    default: return ["type": rawValue]
    }
  }
}

enum Inspector: String, Identifiable, CaseIterable {
  case layers, assets, design, checks
  var id: Self { self }
  var title: String { rawValue.capitalized }
  var icon: String {
    switch self {
    case .layers: "square.3.layers.3d"
    case .assets: "square.grid.2x2"
    case .design: "slider.horizontal.3"
    case .checks: "checkmark.seal"
    }
  }
}

enum FormKind: String, Identifiable {
  case project, layers, design, guide, rename, text, products, comment, logo, rule, colors, sync,
    export, history, profile, account
  var id: String { rawValue }
}

/// Insets relative to the usable part of the display. The stage paints under
/// system UI, while Fit leaves labels and resize handles clear of the controls.
struct CanvasChrome: Equatable {
  let upper: CGFloat
  let lower: CGFloat
  func viewport(in safe: CGRect) -> CGRect {
    let edge = min(60, max(18, safe.width * 0.057))
    let top = upper + 32
    let bottom = lower + 40
    return CGRect(
      x: safe.minX + edge, y: safe.minY + top, width: max(24, safe.width - edge * 2),
      height: max(24, safe.height - top - bottom))
  }
}

struct Camera: Equatable {
  var appliedFit = -1
  var fitted = true
  var offset = CGPoint.zero
  var zoom: CGFloat = 1
  var size = CGSize.zero
  func screen(_ point: CGPoint) -> CGPoint {
    CGPoint(x: offset.x + point.x * zoom, y: offset.y + point.y * zoom)
  }
  func world(_ point: CGPoint) -> CGPoint {
    CGPoint(x: (point.x - offset.x) / zoom, y: (point.y - offset.y) / zoom)
  }
  func screen(_ rect: CGRect) -> CGRect {
    CGRect(
      origin: screen(rect.origin),
      size: CGSize(width: rect.width * zoom, height: rect.height * zoom))
  }
  mutating func focus(at point: CGPoint, to target: CGFloat, movingTo destination: CGPoint? = nil) {
    fitted = false
    let anchor = world(point)
    zoom = min(16, max(0.01, target))
    offset = (destination ?? point) - CGPoint(x: anchor.x * zoom, y: anchor.y * zoom)
  }
  mutating func fit(_ frame: CGRect?, in size: CGSize, viewport: CGRect? = nil) {
    self.size = size
    fitted = true
    let usable =
      viewport
      ?? CanvasChrome(upper: 56, lower: size.height < 400 ? 66 : 116).viewport(
        in: CGRect(origin: .zero, size: size))
    if let frame, frame.width > 0, frame.height > 0 {
      zoom = max(0.01, min(2, usable.width / frame.width, usable.height / frame.height))
    } else {
      zoom = 1
    }
    let p = frame?.centerPoint ?? .zero
    offset = CGPoint(x: usable.midX - p.x * zoom, y: usable.midY - p.y * zoom)
  }
  mutating func resized(to newSize: CGSize) {
    offset.x += (newSize.width - size.width) / 2
    offset.y += (newSize.height - size.height) / 2
    size = newSize
  }
}

struct PinTarget {
  var point: CGPoint
  var thread: Int?
  var agent: Int?
}

private struct UndoStep {
  let before: Payload
  let after: Payload
  let was: [Int]
  let selected: [Int]
  let oldPage: Int
  let page: Int
  let label: String?
  let time: Date
}

@MainActor @Observable
final class Studio {
  private(set) var board: Board
  private(set) var generation = 0
  private(set) var mediaVersion = 0
  var selection: [Int] = []
  var tool: Tool = .move
  var multi = false
  var showGrid = true
  var showPins = true
  var flat = false
  var sheet: FormKind?
  var panel: Inspector = .design
  var leading: Inspector = .layers
  var trailing: Inspector = .design
  var expanded = Set<Int>()
  var leftVisible = true
  var rightVisible = true
  var pin = PinTarget(point: .zero)
  var tabs: [Int]
  var chat: Int?
  var recentAgent: Int?
  var floating = false
  var drafts: [Int: String] = [:]
  var error: String?
  var message: String?
  var fitToken = 0
  var fitSelection: Bool?
  var zoom: CGFloat = 1
  var zoomRequest: CGFloat?
  var camera = Camera()
  var room: ProjectRoom?
  let media = ImageLibrary()
  private(set) var checks: [Payload] = []
  private var undoStack = [UndoStep]()
  private var redoStack = [UndoStep]()
  @ObservationIgnored private var toastTask: Task<Void, Never>?
  @ObservationIgnored private var mediaTask: Task<Void, Never>?
  @ObservationIgnored var onLocalChange: ((Payload) -> Void)?

  init(_ document: Payload) throws {
    let b = try Board(document)
    board = b
    tabs = Array(document.agents.prefix(4).map(\.id))
    if let poster = b.page.children.first(where: { $0["product"].text == "poster" }) {
      selection = [poster.id]
      expanded = [poster.id]
    }
    lint()
  }

  var doc: Payload { board.doc }
  var primary: Item? { selection.last.flatMap { board.items[$0] } }
  var area: CGRect? {
    let rect = selection.compactMap { board.items[$0]?.world }.reduce(CGRect.null) { $0.union($1) }
    return rect.isNull ? nil : rect
  }
  var canUndo: Bool { !undoStack.isEmpty }
  var canRedo: Bool { !redoStack.isEmpty }
  var currentAgent: Payload? { doc.agents.first { $0.id == chat } }
  var lastAgent: Payload? {
    let agents = doc.agents
    if let recentAgent, let agent = agents.first(where: { $0.id == recentAgent }) { return agent }
    if let currentAgent { return currentAgent }
    if let latest = room?.latestAgent, let agent = agents.first(where: { $0.id == latest }) {
      return agent
    }
    return agents.last
  }
  var locked: Bool { selection.contains { board.items[$0]?.locked == true } }
  var pageID: Int { board.page.id }
  func notice(_ text: String) {
    toastTask?.cancel()
    message = text
    toastTask = Task { [weak self] in
      try? await Task.sleep(for: .seconds(3))
      if !Task.isCancelled { self?.message = nil }
    }
  }
  func issue(_ problem: Error) { error = problem.localizedDescription }
  func activity() { room?.activity() }
  func select(_ id: Int?, extend: Bool = false) {
    activity()
    guard let id, let item = board.items[id], item.page == pageID, id != pageID else {
      selection = []
      return
    }
    var parents = Set<Int>()
    var next = item.parent
    while let ancestor = next {
      parents.insert(ancestor)
      next = board.items[ancestor]?.parent
    }
    expanded.formUnion(parents)
    if extend {
      if selection.contains(id) {
        selection.removeAll { $0 == id }
        return
      }
      selection.removeAll { key in
        if parents.contains(key) { return true }
        var parent = board.items[key]?.parent
        while let p = parent {
          if p == id { return true }
          parent = board.items[p]?.parent
        }
        return false
      }
      selection.append(id)
    } else {
      selection = [id]
    }
  }
  func openPanel(_ value: Inspector, asSheet: Bool) {
    activity()
    panel = value
    if value == .layers || value == .assets {
      leading = value
      leftVisible = true
    } else {
      trailing = value
      rightVisible = true
    }
    if asSheet { sheet = (value == .layers || value == .assets) ? .layers : .design }
  }
  func fit(selected: Bool = false) {
    fitSelection = selected
    zoomRequest = nil
    fitToken += 1
  }
  func magnify(_ target: CGFloat) {
    zoomRequest = target
    fitToken += 1
  }
  func go(_ page: Int, selecting id: Int? = nil) {
    do {
      board = try Board(doc, page: page)
      select(id)
      if !floating { chat = nil }
      tool = .move
      sheet = nil
      fit(selected: id != nil)
    } catch { issue(error) }
  }
  func reveal(_ layer: Int) {
    guard let item = board.items[layer] else { return }
    go(item.page, selecting: layer)
  }
  func lint() {
    do { checks = try Engine.perform(doc, ["type": "lint"])["reports"].array } catch {
      checks = []
      issue(error)
    }
  }
  func prepareMedia() {
    mediaTask?.cancel()
    mediaTask = Task { [weak self] in
      guard let self else { return }
      do {
        if try await media.load(document: doc, client: room?.client), !Task.isCancelled {
          mediaVersion += 1
        }
      } catch { if !Task.isCancelled { issue(error) } }
    }
  }
  private func install(_ next: Board, selection ids: [Int], report: Bool = true) {
    let switchPage = next.page.id != pageID
    board = next
    selection = ids.filter { next.items[$0]?.page == next.page.id && $0 != next.page.id }
    generation += 1
    let agentIDs = Set(doc.agents.map(\.id))
    tabs.removeAll { !agentIDs.contains($0) }
    if let recentAgent, !agentIDs.contains(recentAgent) { self.recentAgent = nil }
    if let chat, !agentIDs.contains(chat) {
      self.chat = nil
      floating = false
    }
    if switchPage { fit() }
    if trailing == .checks || panel == .checks { lint() }
    prepareMedia()
    if report {
      if let room { room.edited() } else { onLocalChange?(doc) }
    }
  }
  func receive(_ document: Payload) throws {
    try install(Board(document, page: pageID), selection: selection, report: false)
  }
  @discardableResult
  func edit(_ command: Fields, grouping: String? = nil) -> Payload? {
    edit([command], grouping: grouping)
  }
  @discardableResult
  func edit(_ commands: [Fields], grouping: String? = nil) -> Payload? {
    do {
      activity()
      let result = try Engine.update(doc, page: pageID, selection: selection, commands: commands)
      let output = result["result"]
      try commit(
        result["document"], page: output["page"].int,
        selecting: output["selection"].array.map(\.int), grouping: grouping)
      return output
    } catch {
      issue(error)
      return nil
    }
  }
  func commit(_ document: Payload, page: Int, selecting ids: [Int], grouping: String? = nil) throws
  {
    let next = try Board(document, page: page)
    let previous = undoStack.last
    let join =
      grouping != nil && grouping == previous?.label && previous?.selected == selection
      && (previous?.time.timeIntervalSinceNow ?? -5) > -0.55
    let start = join ? undoStack.removeLast() : nil
    undoStack.append(
      UndoStep(
        before: start?.before ?? doc, after: document, was: start?.was ?? selection, selected: ids,
        oldPage: start?.oldPage ?? pageID, page: page, label: grouping, time: Date()))
    if undoStack.count > 50 { undoStack.removeFirst() }
    redoStack = []
    install(next, selection: ids)
  }
  func history(redo: Bool = false) {
    guard let step = redo ? redoStack.last : undoStack.last else { return }
    do {
      let updated = try Engine.rebase(
        redo ? step.after : step.before, from: redo ? step.before : step.after, onto: doc)
      let next = try Board(updated, page: redo ? step.page : step.oldPage)
      if redo {
        undoStack.append(redoStack.removeLast())
      } else {
        redoStack.append(undoStack.removeLast())
      }
      install(next, selection: redo ? step.selected : step.was)
    } catch { self.error = "A newer edit changed the same property. Undo would overwrite it." }
  }
  @discardableResult
  func set(_ id: Int, _ field: String, _ value: Any) -> Bool {
    edit(Engine.set(id, field, value), grouping: "\(id).\(field)") != nil
  }
  @discardableResult
  func apply(_ op: String, _ data: Fields) -> Bool { edit(Engine.apply(op, data)) != nil }
}
