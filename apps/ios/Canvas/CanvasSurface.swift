import SwiftUI
import UIKit

struct CanvasSurface: UIViewRepresentable {
  let studio: Studio
  let chrome: CanvasChrome

  func makeUIView(context: Context) -> StageView { StageView(studio: studio, chrome: chrome) }
  func updateUIView(_ view: StageView, context: Context) {
    view.chrome = chrome
    view.sync()
  }
  static func dismantleUIView(_ view: StageView, coordinator: ()) { view.detach() }
}

// UIKit owns safe areas, pinch anchoring, pins and coalesced Pencil samples.
// Rune owns the Metal view, inline text input and layer interactions.
@MainActor
final class StageView: UIView {
  private static var counter: UInt64 = 0
  private static let hosts = NSMapTable<NSNumber, StageView>.strongToWeakObjects()
  private let token: UInt64
  private let studio: Studio
  private let surface: UIView
  private var handle: UnsafeMutableRawPointer?
  private var camera: Camera
  private var viewport = CGRect.null
  private var generation = -1
  private var epoch = 0
  private var previous: Data?
  private var mediaVersion = -1
  private var uploaded: [Int: String] = [:]
  private var current = [ObjectIdentifier: CGPoint]()
  private var start: CGPoint?
  private var pinch: (camera: Camera, center: CGPoint, distance: CGFloat)?
  private(set) var editing = false
  private var pinButtons: [Int: UIButton] = [:]
  var chrome: CanvasChrome { didSet { if chrome != oldValue { setNeedsLayout() } } }

  init(studio: Studio, chrome: CanvasChrome) {
    self.studio = studio
    self.chrome = chrome
    self.camera = studio.camera
    Self.counter += 1
    token = Self.counter
    var board: UnsafeMutableRawPointer?
    let raw = ac_stage_create(
      token,
      { id, ptr, count in
        let event = Data(bytes: ptr, count: count)
        // Don't mutate SwiftUI state during layout or a Rune render pass.
        DispatchQueue.main.async {
          StageView.hosts.object(forKey: NSNumber(value: id))?.receive(event)
        }
      }, &board)
    handle = board
    surface = Unmanaged<UIView>.fromOpaque(raw).takeRetainedValue()
    super.init(frame: .zero)
    Self.hosts.setObject(self, forKey: NSNumber(value: token))
    clipsToBounds = true
    isMultipleTouchEnabled = true
    accessibilityIdentifier = "canvas.surface"
    accessibilityLabel = "Design canvas"
    accessibilityHint = "Use Layers to select and edit artwork."
    accessibilityTraits = [.allowsDirectInteraction]
    addSubview(surface)
    registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (view: StageView, _) in view.sync()
    }
  }
  required init?(coder: NSCoder) { nil }

  func detach() {
    Self.hosts.removeObject(forKey: NSNumber(value: token))
    if let handle { ac_stage_release(handle) }
    handle = nil
  }
  private func wake() { rune_ios_view_wake(Unmanaged.passUnretained(surface).toOpaque()) }

  func sync() {
    guard let handle else { return }
    let s = studio
    let replace = generation != s.generation
    if replace { epoch += 1 }
    let state: Fields = [
      "generation": epoch, "page": s.pageID, "selection": s.selection,
      "tool": s.tool == .move ? "select" : s.tool.rawValue,
      "grid": s.showGrid, "flat": s.flat, "dark": traitCollection.userInterfaceStyle == .dark,
      "blocked": s.sheet != nil || (s.chat != nil && !s.floating),
      "focus": false, "constrain": false, "fit": 0,
    ]
    do {
      let data = try JSONSerialization.data(withJSONObject: state, options: .sortedKeys)
      if replace || data != previous {
        let doc = replace ? String(decoding: try s.doc.encoded(), as: UTF8.self) : nil
        guard ac_stage_sync(handle, String(decoding: data, as: UTF8.self), doc) else {
          throw CanvasIssue("Couldn’t load the project into the canvas.")
        }
        previous = data
        generation = s.generation
        accessibilityValue = s.primary?.name ?? s.board.page.name
        wake()
      }
      if replace || mediaVersion != s.mediaVersion {
        mediaVersion = s.mediaVersion
        uploadImages(handle)
      }
      updatePins()
      if camera.appliedFit != s.fitToken { setNeedsLayout() }
    } catch {
      let message = error.localizedDescription
      DispatchQueue.main.async { [weak self] in self?.studio.error = message }
    }
  }

  private func receive(_ bytes: Data) {
    do {
      let event = try Payload(data: bytes)
      guard event["generation"].int == epoch, studio.generation == generation else { return }
      let page = event["page"].int
      let ids = event["selection"].array.map(\.int)
      if event["document"].exists {
        try studio.commit(event["document"], page: page, selecting: ids)
        // The renderer has this exact revision already. Keep its editing state.
        generation = studio.generation
      } else if page != studio.pageID {
        studio.go(page, selecting: ids.last)
      } else if ids != studio.selection {
        studio.selection = ids
      }
      for id in ids {
        var parent = studio.board.items[id]?.parent
        while let key = parent {
          studio.expanded.insert(key)
          parent = studio.board.items[key]?.parent
        }
      }
      editing = event["editing"].bool
      let tool = Tool(rawValue: event["tool"].text) ?? .move
      if studio.tool != tool { studio.tool = tool }
      if event["comment"].exists { studio.at(event["comment"].point) }
      if event["error"].exists { studio.error = event["error"].text }
      let cam = event["camera"]
      if pinch == nil, camera.size == bounds.size, camera.size != .zero,
        camera.offset.distance(to: cam.point) > 0.1 || abs(camera.zoom - cam["zoom"].value) > 0.0001
      {
        camera.offset = cam.point
        camera.zoom = cam["zoom"].value
        camera.fitted = false
        studio.camera = camera
        studio.zoom = camera.zoom
        updatePins()
      }
    } catch {
      generation = -1
      studio.issue(error)
      sync()
    }
  }

  private func uploadImages(_ handle: UnsafeMutableRawPointer) {
    uploaded = uploaded.filter {
      studio.board.items[$0.key]?.node["kind"]["data_uri"].text == $0.value
    }
    for item in studio.board.items.values where item.node.kind == "image" {
      let ref = item.node["kind"]["data_uri"].text
      guard uploaded[item.id] != ref, let image = studio.media[ref]?.cgImage else { continue }
      let w = image.width
      let h = image.height
      guard
        let context = CGContext(
          data: nil, width: w, height: h, bitsPerComponent: 8,
          bytesPerRow: w * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            | CGBitmapInfo.byteOrder32Big.rawValue),
        let bytes = context.data
      else { continue }
      context.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
      if ac_stage_image(
        handle, UInt64(item.id), UInt32(w), UInt32(h),
        bytes.assumingMemoryBound(to: UInt8.self), w * h * 4)
      {
        uploaded[item.id] = ref
      }
    }
    wake()
  }

  override func safeAreaInsetsDidChange() {
    super.safeAreaInsetsDidChange()
    setNeedsLayout()
  }
  override func layoutSubviews() {
    super.layoutSubviews()
    surface.frame = bounds
    guard bounds.width > 2, bounds.height > 2 else { return }
    var safe = bounds
    if let window {
      let usable = convert(window.safeAreaLayoutGuide.layoutFrame, from: window).intersection(
        bounds)
      if !usable.isEmpty { safe = usable }
    }
    let next = chrome.viewport(in: safe)
    let requested = camera.appliedFit != studio.fitToken
    guard requested || camera.size != bounds.size || viewport != next else { return }
    viewport = next
    if requested, let zoom = studio.zoomRequest, camera.size != .zero {
      camera.resized(to: bounds.size)
      camera.focus(at: viewport.centerPoint, to: zoom)
    } else if requested || camera.fitted {
      let selected = studio.fitSelection ?? (bounds.width < 560 && bounds.height > bounds.width)
      camera.fit(
        selected ? (studio.area ?? studio.board.bounds) : studio.board.bounds,
        in: bounds.size, viewport: viewport)
    } else {
      camera.resized(to: bounds.size)
    }
    camera.appliedFit = studio.fitToken
    publishCamera()
  }

  private func publishCamera() {
    guard let handle else { return }
    ac_stage_camera(
      handle, Float(bounds.width), Float(bounds.height),
      Float(camera.offset.x), Float(camera.offset.y), Float(camera.zoom))
    wake()
    updatePins()
    DispatchQueue.main.async { [weak self] in
      guard let self, self.handle != nil else { return }
      self.studio.camera = self.camera
      self.studio.zoom = self.camera.zoom
    }
  }

  private func updatePins() {
    let pins =
      studio.showPins ? studio.board.view["pins"].array.filter { !$0["resolved"].bool } : []
    for (key, button) in pinButtons where !pins.contains(where: { $0.id == key }) {
      button.removeFromSuperview()
      pinButtons[key] = nil
    }
    for pin in pins {
      let p = camera.screen(pin["point"].point)
      let button = pinButtons[pin.id] ?? UIButton(type: .custom)
      if button.superview == nil {
        button.backgroundColor = .systemBlue
        button.tintColor = .white
        button.setImage(UIImage(systemName: "bubble.left.fill"), for: .normal)
        button.layer.cornerRadius = 15
        button.layer.maskedCorners = [
          .layerMinXMinYCorner, .layerMaxXMinYCorner, .layerMaxXMaxYCorner,
        ]
        button.layer.borderWidth = 1.5
        button.layer.borderColor = UIColor.white.cgColor
        button.addTarget(self, action: #selector(openPin), for: .touchUpInside)
        button.tag = pin.id
        button.accessibilityLabel = "Open comment"
        addSubview(button)
        pinButtons[pin.id] = button
      }
      button.frame = CGRect(x: p.x - 2, y: p.y - 31, width: 31, height: 31)
    }
  }
  @objc private func openPin(_ button: UIButton) {
    if let pin = studio.board.view["pins"].array.first(where: { $0.id == button.tag }) {
      studio.at(pin["point"].point, thread: pin.id, agent: pin["agent"].int)
    }
  }

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard let hit = super.hitTest(point, with: event) else { return nil }
    if !editing && (hit === surface || hit.isDescendant(of: surface)) { return self }
    return hit
  }
  enum Phase: UInt8 { case down, move, up, cancel }
  func stroke(
    _ phase: Phase, from start: CGPoint, at p: CGPoint, taps: UInt32 = 1, stylus: Bool = false
  ) {
    guard let handle else { return }
    ac_stage_touch(
      handle, phase.rawValue, Float(p.x), Float(p.y), Float(start.x), Float(start.y),
      taps, stylus, studio.multi)
    wake()
  }
  private func send(_ phase: Phase, _ touch: UITouch) {
    guard let start else { return }
    stroke(
      phase, from: start, at: touch.location(in: self), taps: UInt32(touch.tapCount),
      stylus: touch.type == .pencil)
  }
  private func pair() -> (CGPoint, CGFloat)? {
    guard current.count == 2, let a = current.values.first, let b = current.values.dropFirst().first
    else { return nil }
    return (.init(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2), max(1, a.distance(to: b)))
  }
  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    studio.activity()
    for touch in touches { current[ObjectIdentifier(touch)] = touch.location(in: self) }
    guard let touch = touches.first else { return }
    if let (point, distance) = pair() {
      send(.cancel, touch)
      start = nil
      pinch = (camera, point, distance)
    } else if current.count == 1, pinch == nil {
      start = touch.location(in: self)
      send(.down, touch)
    }
  }
  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
    for touch in touches { current[ObjectIdentifier(touch)] = touch.location(in: self) }
    if let pinch, let (center, distance) = pair() {
      camera = pinch.camera
      camera.focus(at: pinch.center, to: camera.zoom * distance / pinch.distance, movingTo: center)
      publishCamera()
    } else if current.count == 1, pinch == nil, let touch = touches.first {
      if touch.type == .pencil || studio.tool.drawsPath {
        for sample in event?.coalescedTouches(for: touch) ?? [touch] { send(.move, sample) }
      } else {
        send(.move, touch)
      }
    }
  }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    for touch in touches { current.removeValue(forKey: ObjectIdentifier(touch)) }
    guard current.isEmpty else { return }
    if let touch = touches.first { send(.up, touch) }
    start = nil
    pinch = nil
  }
  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
    if let touch = touches.first { send(.cancel, touch) }
    current.removeAll()
    start = nil
    pinch = nil
  }
}
