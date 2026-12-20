import SwiftUI
import UIKit

struct CanvasSurface: UIViewRepresentable {
  let studio: Studio
  let chrome: CanvasChrome
  func makeUIView(context: Context) -> StageView { StageView(studio: studio, chrome: chrome) }
  func updateUIView(_ view: StageView, context: Context) {
    view.chrome = chrome
    view.sync(studio)
  }
}

@MainActor
final class StageView: UIView {
  enum GestureAction {
    case pan, move
    case resize(Int)
    case draw(Tool)
    case pick(Int?)
    case pin(Int)
  }
  struct Drag {
    let action: GestureAction
    let start: CGPoint
    let world: CGPoint
    let camera: Camera
    let rect: CGRect?
    let selection: Set<Int>
    let generation: Int
    var points: [CGPoint]
    var last: CGPoint
    var moved: Bool { start.distance(to: last) > 3 }
  }
  struct Pinch {
    let camera: Camera
    let distance: CGFloat
    let center: CGPoint
  }
  private var studio: Studio
  private var camera: Camera
  private let painter = ScenePainter()
  var chrome: CanvasChrome { didSet { if chrome != oldValue { setNeedsLayout() } } }
  private var lastViewport = CGRect.null
  private var drag: Drag?
  private var preview: DragPreview?
  private var pinch: Pinch?
  private var current = [ObjectIdentifier: CGPoint]()
  private var lastTap: (Int, TimeInterval)?
  private var lastGeneration = -1
  private var drawnPage = -1
  private var drawnTool: Tool?
  private var drawnSelection = [Int]()
  private var captions: [(id: Int, hit: CGRect)] = []
  private var drawnFlags = [Bool]()
  private var lastMedia = -1

  init(studio: Studio, chrome: CanvasChrome) {
    self.chrome = chrome
    self.studio = studio
    self.camera = studio.camera
    super.init(frame: .zero)
    isMultipleTouchEnabled = true
    isOpaque = true
    contentMode = .redraw
    clipsToBounds = true
    accessibilityIdentifier = "canvas.surface"
    accessibilityLabel = "Design canvas"
    accessibilityHint = "Use Layers to select and edit artwork."
    isAccessibilityElement = true
    accessibilityTraits = [.allowsDirectInteraction]
    registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (view: StageView, _) in
      view.setNeedsDisplay()
    }
  }
  required init?(coder: NSCoder) { nil }

  func sync(_ state: Studio) {
    if studio !== state {
      studio = state
      camera = state.camera
      lastViewport = .null
      lastGeneration = -1
      reset()
    }
    let flags = [state.showGrid, state.showPins, state.flat]
    if drawnTool != state.tool || lastGeneration != state.generation || drawnPage != state.pageID
      || drawnSelection != state.selection || flags != drawnFlags || lastMedia != state.mediaVersion
    {
      if let drag, drag.generation != state.generation || drawnPage != state.pageID { reset() }
      drawnTool = state.tool
      lastGeneration = state.generation
      drawnPage = state.pageID
      drawnSelection = state.selection
      drawnFlags = flags
      lastMedia = state.mediaVersion
      accessibilityValue = state.primary?.name ?? state.board.page.name
      setNeedsDisplay()
    }
    if camera.appliedFit != state.fitToken { setNeedsLayout() }
  }
  override func safeAreaInsetsDidChange() {
    super.safeAreaInsetsDidChange()
    setNeedsLayout()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.width > 2, bounds.height > 2 else { return }
    var safe = bounds
    if let window {
      let usable = convert(window.safeAreaLayoutGuide.layoutFrame, from: window).intersection(
        bounds)
      if !usable.isEmpty { safe = usable }
    }
    let viewport = chrome.viewport(in: safe)
    let requested = camera.appliedFit != studio.fitToken
    let resized = camera.size != bounds.size || viewport != lastViewport
    guard requested || resized else { return }
    lastViewport = viewport
    if requested, let zoom = studio.zoomRequest, camera.size != .zero {
      camera.resized(to: bounds.size)
      camera.focus(at: viewport.centerPoint, to: zoom)
    } else if requested || camera.fitted {
      let selected = studio.fitSelection ?? (bounds.width < 560 && bounds.height > bounds.width)
      camera.fit(
        selected ? (studio.area ?? studio.board.bounds) : studio.board.bounds, in: bounds.size,
        viewport: viewport)
    } else {
      camera.resized(to: bounds.size)
    }
    camera.appliedFit = studio.fitToken
    publishCamera()
  }
  private func publishCamera() {
    studio.camera = camera
    if abs(studio.zoom - camera.zoom) > 0.0001 {
      DispatchQueue.main.async { [weak self] in
        guard let self else { return }
        self.studio.zoom = self.camera.zoom
      }
    }
    setNeedsDisplay()
  }
  static func grips(_ rect: CGRect) -> [CGPoint] {
    let l = rect.minX
    let m = rect.midX
    let r = rect.maxX
    let t = rect.minY
    let c = rect.midY
    let b = rect.maxY
    return [
      .init(x: l, y: t), .init(x: m, y: t), .init(x: r, y: t), .init(x: r, y: c), .init(x: r, y: b),
      .init(x: m, y: b), .init(x: l, y: b), .init(x: l, y: c),
    ]
  }
  private func tintLabel(
    _ title: String, point: CGPoint, active: Bool = false, maxWidth: CGFloat = 300
  ) {
    let attrs: [NSAttributedString.Key: Any] = [
      .font: UIFont.systemFont(ofSize: 12, weight: .medium),
      .foregroundColor: active ? UIColor.systemBlue : UIColor.secondaryLabel,
    ]
    let style = NSMutableParagraphStyle()
    style.lineBreakMode = .byTruncatingTail
    (title as NSString).draw(
      in: CGRect(x: point.x, y: point.y, width: max(16, maxWidth), height: 18),
      withAttributes: attrs.merging([.paragraphStyle: style]) { _, x in x })
  }
  override func draw(_ rect: CGRect) {
    guard let ctx = UIGraphicsGetCurrentContext() else { return }
    let dark = traitCollection.userInterfaceStyle == .dark
    UIColor(rgb: dark ? 0x1b1c20 : 0xedeef2).setFill()
    ctx.fill(bounds)
    if studio.showGrid {
      var step = camera.zoom * 64
      while step < 18 { step *= 2 }
      while step > 38 { step /= 2 }
      let startX = camera.offset.x.truncatingRemainder(dividingBy: step)
      let startY = camera.offset.y.truncatingRemainder(dividingBy: step)
      UIColor(rgb: dark ? 0x38393f : 0xc8cbd2).setFill()
      for x in stride(from: startX, through: bounds.width, by: step) {
        for y in stride(from: startY, through: bounds.height, by: step) {
          ctx.fillEllipse(in: CGRect(x: x, y: y, width: 1.2, height: 1.2))
        }
      }
    }
    ctx.saveGState()
    ctx.translateBy(x: camera.offset.x, y: camera.offset.y)
    ctx.scaleBy(x: camera.zoom, y: camera.zoom)
    painter.draw(ctx, studio: studio, preview: preview)
    ctx.restoreGState()
    captions.removeAll(keepingCapacity: true)
    let frames = studio.board.page.children.compactMap { top -> (Payload, CGRect, CGRect)? in
      guard !top["hidden"].bool, ["frame", "section", "component"].contains(top.kind) else {
        return nil
      }
      let b =
        preview?.ids.contains(top.id) == true
        ? preview?.frame(top.frame, parent: .zero) ?? top.frame : top.frame
      let area = camera.screen(b)
      guard area.intersects(bounds.insetBy(dx: 0, dy: -28)) else { return nil }
      return (top, b, area)
    }
    for (top, b, area) in frames {
      let chosen = studio.selection.contains(top.id)
      let caption = CGRect(x: area.minX, y: area.minY - 24, width: area.width, height: 22)
      // Do not cover a neighboring product or leave a sliver of text
      // at the edge of the window. Hit areas match the visible labels.
      guard area.width >= (chosen ? 56 : 100), caption.minX >= 0,
        caption.intersection(bounds).width >= min(94, area.width),
        !frames.contains(where: { $0.2.intersects(caption) })
      else { continue }
      captions.append((top.id, caption))
      let showSize = chosen && area.width > 162
      tintLabel(
        top.name, point: CGPoint(x: area.minX, y: area.minY - 22), active: chosen,
        maxWidth: area.width - (showSize ? 99 : 0))
      if showSize {
        let label = "\(Int(b.width.rounded())) × \(Int(b.height.rounded()))"
        let width = (label as NSString).size(withAttributes: [
          .font: UIFont.systemFont(ofSize: 12, weight: .medium)
        ]).width
        tintLabel(label, point: CGPoint(x: area.maxX - width, y: area.minY - 22))
      }
    }
    if let box = preview?.after ?? studio.area {
      let area = camera.screen(box)
      ctx.saveGState()
      if studio.selection.count == 1, let rotation = studio.primary?.node["rotation"].value,
        rotation != 0
      {
        ctx.translateBy(x: area.midX, y: area.midY)
        ctx.rotate(by: rotation * .pi / 180)
        ctx.translateBy(x: -area.midX, y: -area.midY)
      }
      UIColor.systemBlue.setStroke()
      ctx.setLineWidth(1.25)
      ctx.stroke(area)
      if studio.tool == .move && !studio.locked {
        for (i, p) in Self.grips(area).enumerated() {
          if (area.width < 54 || area.height < 54) && i % 2 == 1 { continue }
          let grip = CGRect(x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7)
          UIColor.white.setFill()
          ctx.fill(grip)
          ctx.stroke(grip)
        }
      }
      ctx.restoreGState()
      if area.width >= 32, area.maxY < bounds.height - 92 {
        let label = "\(Int(box.width.rounded())) × \(Int(box.height.rounded()))" as NSString
        let attributes: [NSAttributedString.Key: Any] = [
          .font: UIFont.systemFont(ofSize: 11, weight: .semibold), .foregroundColor: UIColor.white,
        ]
        let size = label.size(withAttributes: attributes)
        let bubble = CGRect(
          x: area.midX - size.width / 2 - 8, y: area.maxY + 10, width: size.width + 16, height: 21)
        UIColor.systemBlue.setFill()
        UIBezierPath(roundedRect: bubble, cornerRadius: 6).fill()
        label.draw(
          at: CGPoint(x: bubble.minX + 8, y: bubble.minY + 3.5), withAttributes: attributes)
      }
    }
    if let drag, case .draw(let tool) = drag.action, drag.moved {
      ctx.setLineWidth(1.8)
      UIColor.systemBlue.setStroke()
      UIColor.systemBlue.withAlphaComponent(0.08).setFill()
      if tool.drawsPath {
        ctx.beginPath()
        ctx.move(to: drag.start)
        for p in drag.points.dropFirst() { ctx.addLine(to: camera.screen(p)) }
        ctx.strokePath()
      } else if tool != .comment {
        let shape = CGRect(
          origin: drag.start,
          size: CGSize(width: drag.last.x - drag.start.x, height: drag.last.y - drag.start.y)
        ).standardized
        if tool == .ellipse {
          ctx.addEllipse(in: shape)
        } else if tool == .arrow || tool == .line {
          ctx.move(to: drag.start)
          ctx.addLine(to: drag.last)
        } else {
          ctx.addRect(shape)
        }
        ctx.drawPath(using: .fillStroke)
      }
    }
    if studio.showPins {
      for pin in pins {
        let p = camera.screen(pin["point"].point)
        let r = CGRect(x: p.x - 2, y: p.y - 31, width: 31, height: 31)
        let path = UIBezierPath(
          roundedRect: r, byRoundingCorners: [.topLeft, .topRight, .bottomRight],
          cornerRadii: CGSize(width: 15, height: 15))
        UIColor.systemBlue.setFill()
        UIColor.white.setStroke()
        path.lineWidth = 1.6
        path.fill()
        path.stroke()
        UIImage(systemName: "bubble.left.fill")?.withTintColor(
          .white, renderingMode: .alwaysOriginal
        ).draw(in: r.insetBy(dx: 8, dy: 9))
      }
    }
  }
  private var pins: [Payload] { studio.board.view["pins"].array.filter { !$0["resolved"].bool } }
  private func reset() {
    current.removeAll()
    drag = nil
    preview = nil
    pinch = nil
    setNeedsDisplay()
  }
  private func touchPair() -> (CGPoint, CGFloat)? {
    guard current.count == 2, let a = current.values.first, let b = current.values.dropFirst().first
    else { return nil }
    return (.init(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2), max(1, a.distance(to: b)))
  }
  private func pick(at point: CGPoint, stylus: Bool) -> GestureAction {
    let position = camera.world(point)
    if studio.showPins,
      let pin = pins.last(where: { p in
        let loc = camera.screen(p["point"].point)
        return point.distance(to: CGPoint(x: loc.x + 13, y: loc.y - 15)) < 20
      })
    {
      return .pin(pin.id)
    }
    if studio.tool == .hand { return .pan }
    if stylus && studio.tool == .move { return .draw(.pencil) }
    if studio.tool != .move { return .draw(studio.tool) }
    if let area = studio.area, !studio.locked {
      let bounds = camera.screen(area)
      let targets = Self.grips(bounds).enumerated().filter {
        (bounds.width > 54 && bounds.height > 54) || $0.offset % 2 == 0
      }
      if let grip = targets.min(by: {
        $0.element.distance(to: point) < $1.element.distance(to: point)
      }),
        grip.element.distance(to: point) < (stylus ? 7 : 13)
      {
        return .resize(grip.offset)
      }
    }
    if let label = captions.last(where: { $0.hit.contains(point) }) { return .pick(label.id) }
    let id = try? studio.board.hit(position, tolerance: (stylus ? 2 : 5) / camera.zoom)
    guard let id else { return .pan }
    if studio.multi { return .pick(id) }
    if !studio.selection.contains(id) { studio.select(id) }
    return studio.locked ? .pick(id) : .move
  }
  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    studio.activity()
    for touch in touches { current[ObjectIdentifier(touch)] = touch.location(in: self) }
    if let pair = touchPair() {
      pinch = Pinch(camera: camera, distance: pair.1, center: pair.0)
      drag = nil
      preview = nil
      setNeedsDisplay()
      return
    }
    guard current.count == 1, pinch == nil, let touch = touches.first else { return }
    let start = touch.location(in: self)
    let action = pick(at: start, stylus: touch.type == .pencil)
    let world = camera.world(start)
    drag = Drag(
      action: action, start: start, world: world, camera: camera, rect: studio.area,
      selection: Set(studio.selection), generation: studio.generation, points: [world], last: start)
    setNeedsDisplay()
  }
  private func updateDrag(_ point: CGPoint) {
    guard var d = drag else { return }
    d.last = point
    let location = d.camera.world(point)
    let delta = location - d.world
    if d.moved {
      switch d.action {
      case .pan:
        camera.fitted = false
        camera.offset = d.camera.offset + (point - d.start)
        publishCamera()
      case .move, .resize:
        if let original = d.rect {
          var next = original.shifted(CGPoint(x: delta.x.rounded(), y: delta.y.rounded()))
          if case .resize(let grip) = d.action {
            var x = original.minX
            var y = original.minY
            var x2 = original.maxX
            var y2 = original.maxY
            if [0, 6, 7].contains(grip) { x = min(x2 - 1, x + delta.x) }
            if [2, 3, 4].contains(grip) { x2 = max(x + 1, x2 + delta.x) }
            if [0, 1, 2].contains(grip) { y = min(y2 - 1, y + delta.y) }
            if [4, 5, 6].contains(grip) { y2 = max(y + 1, y2 + delta.y) }
            next = CGRect(
              x: x.rounded(), y: y.rounded(), width: (x2 - x).rounded(), height: (y2 - y).rounded())
          }
          preview = DragPreview(ids: d.selection, before: original, after: next)
        }
      case .draw(let tool) where tool.drawsPath:
        if let last = d.points.last, last.distance(to: location) * camera.zoom > 1.7 {
          d.points.append(location)
        }
      default: break
      }
    } else {
      preview = nil
    }
    drag = d
    setNeedsDisplay()
  }
  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
    studio.activity()
    for touch in touches { current[ObjectIdentifier(touch)] = touch.location(in: self) }
    if let pinch, let pair = touchPair() {
      camera = pinch.camera
      camera.focus(
        at: pinch.center, to: pinch.camera.zoom * pair.1 / pinch.distance, movingTo: pair.0)
      publishCamera()
    } else if current.count == 1, pinch == nil, let touch = touches.first {
      if case .draw(let tool) = drag?.action, tool.drawsPath,
        let samples = event?.coalescedTouches(for: touch)
      {
        for sample in samples { updateDrag(sample.location(in: self)) }
      } else {
        updateDrag(touch.location(in: self))
      }
    }
  }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    for touch in touches { current.removeValue(forKey: ObjectIdentifier(touch)) }
    guard current.isEmpty else { return }
    defer { reset() }
    guard pinch == nil, let touch = touches.first, drag != nil else { return }
    updateDrag(touch.location(in: self))
    guard let d = drag, d.generation == studio.generation else { return }
    let end = d.camera.world(d.last)
    switch d.action {
    case .pin(let id):
      if let pin = pins.first(where: { $0.id == id }) {
        studio.at(pin["point"].point, thread: id, agent: pin["agent"].int)
      }
    case .pan:
      if !d.moved && studio.tool == .move { studio.select(nil) }
    case .pick(let id):
      studio.select(id, extend: studio.multi)
    case .move:
      if let preview {
        let by = preview.after.origin - preview.before.origin
        studio.edit(["op": "translate", "by": by.fields])
      } else if let id = studio.primary?.id {
        if lastTap?.0 == id, touch.timestamp - (lastTap?.1 ?? 0) < 0.38 {
          if let hit = try? studio.board.hit(end, tolerance: 3 / camera.zoom, deep: true) {
            studio.select(hit)
          }
          if studio.primary?.node.kind == "text" { studio.sheet = .text }
          lastTap = nil
        } else {
          lastTap = (id, touch.timestamp)
        }
      }
    case .resize:
      if let preview {
        studio.edit(["op": "resize", "bounds": preview.after.fields, "scale": true])
      }
    case .draw(let tool):
      studio.create(tool, from: d.world, to: end, points: d.points)
    }
  }
  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { reset() }
}
