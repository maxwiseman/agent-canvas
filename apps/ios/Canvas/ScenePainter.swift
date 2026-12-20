import CoreImage
import UIKit

extension UIColor {
  convenience init(rgb: Int) {
    self.init(
      red: CGFloat((rgb >> 16) & 255) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
      blue: CGFloat(rgb & 255) / 255, alpha: 1)
  }
  var rgb: Int? {
    var r: CGFloat = 0
    var g: CGFloat = 0
    var b: CGFloat = 0
    var a: CGFloat = 0
    guard getRed(&r, green: &g, blue: &b, alpha: &a) else { return nil }
    func byte(_ value: CGFloat) -> Int { Int((min(1, max(0, value)) * 255).rounded()) }
    return byte(r) << 16 | byte(g) << 8 | byte(b)
  }
}

struct DragPreview {
  let ids: Set<Int>
  let before: CGRect
  let after: CGRect
  func frame(_ rect: CGRect, parent: CGPoint) -> CGRect {
    let sx = after.width / max(0.01, before.width)
    let sy = after.height / max(0.01, before.height)
    return CGRect(
      x: after.minX + (parent.x + rect.minX - before.minX) * sx - parent.x,
      y: after.minY + (parent.y + rect.minY - before.minY) * sy - parent.y,
      width: rect.width * sx, height: rect.height * sy)
  }
}

@MainActor
final class ScenePainter {
  private static let effects = CIContext(options: [.cacheIntermediates: false])
  private var clothing = [Int: UIImage]()
  private var revision = -1
  private var pageID = -1
  private var mediaVersion = -1
  private var paths = [String: CGPath]()
  private let canvasSpace = CGColorSpace(name: CGColorSpace.sRGB)!

  func draw(
    _ context: CGContext, studio: Studio, preview: DragPreview? = nil, flat: Bool? = nil,
    only: Set<Int> = []
  ) {
    if revision != studio.generation || pageID != studio.pageID
      || mediaVersion != studio.mediaVersion
    {
      revision = studio.generation
      pageID = studio.pageID
      mediaVersion = studio.mediaVersion
      clothing.removeAll()
      paths.removeAll()
    }
    func visit(_ node: Payload, _ offset: CGPoint) {
      if only.isEmpty || only.contains(node.id) {
        if offset != .zero {
          context.saveGState()
          context.translateBy(x: offset.x, y: offset.y)
        }
        layer(context, studio, node, origin: offset, preview: preview, flat: flat ?? studio.flat)
        if offset != .zero { context.restoreGState() }
      } else {
        for child in node.children { visit(child, offset + node.frame.origin) }
      }
    }
    for node in studio.board.view["page"].children { visit(node, .zero) }
  }

  func render(_ studio: Studio, selection: [Int], scale: CGFloat = 1, flat: Bool? = nil) throws
    -> UIImage
  {
    let selected = Set(selection)
    let box =
      selected.isEmpty
      ? studio.board.bounds
      : selected.compactMap { studio.board.items[$0]?.world }.reduce(CGRect.null) { $0.union($1) }
    guard let box, !box.isNull, !box.isEmpty, scale > 0 else {
      throw CanvasIssue("Add artwork to export this page.")
    }
    let w = ceil(box.width * scale)
    let h = ceil(box.height * scale)
    guard w > 0, h > 0, w * h <= 32_000_000, max(w, h) <= 16384 else {
      throw CanvasIssue("Choose a smaller export size or select fewer layers.")
    }
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    format.preferredRange = .standard
    return UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: format).image {
      output in
      let context = output.cgContext
      context.scaleBy(x: scale, y: scale)
      context.translateBy(x: -box.minX, y: -box.minY)
      draw(context, studio: studio, flat: flat, only: selected)
    }
  }

  func thumbnail(_ studio: Studio, source: Int) -> UIImage? {
    guard let layer = studio.board.items[source]?.node, layer.frame.width > 0,
      layer.frame.height > 0
    else { return nil }
    let rect = layer.frame
    let scale = 80 / max(rect.width, rect.height)
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    return UIGraphicsImageRenderer(size: CGSize(width: 80, height: 80), format: format).image {
      output in
      let context = output.cgContext
      context.translateBy(x: 40, y: 40)
      context.scaleBy(x: scale, y: scale)
      context.translateBy(x: -rect.midX, y: -rect.midY)
      self.layer(context, studio, layer, origin: .zero, preview: nil, flat: true)
    }
  }

  private func shape(_ node: Payload, _ bounds: CGRect) -> CGPath {
    if node.kind == "ellipse" { return CGPath(ellipseIn: bounds, transform: nil) }
    if node.kind != "vector" {
      let radius = min(node["radius"].value, bounds.width / 2, bounds.height / 2)
      return CGPath(roundedRect: bounds, cornerWidth: radius, cornerHeight: radius, transform: nil)
    }
    let key = "\(node.id):\(bounds.width):\(bounds.height)"
    if let path = paths[key] { return path }
    let path = CGMutablePath()
    func point(_ p: Payload) -> CGPoint {
      .init(x: p["x"].value * bounds.width, y: p["y"].value * bounds.height)
    }
    for contour in node["kind"]["paths"].array {
      let vertices = contour["vertices"].array
      guard let first = vertices.first else { continue }
      path.move(to: point(first["at"]))
      var previous = first
      for i in 1..<(vertices.count + (contour["closed"].bool ? 1 : 0)) {
        let vertex = vertices[i % vertices.count]
        let start = point(previous["outgoing"])
        let end = point(vertex["incoming"])
        let at = point(vertex["at"])
        if start == point(previous["at"]) && end == at {
          path.addLine(to: at)
        } else {
          path.addCurve(to: at, control1: start, control2: end)
        }
        previous = vertex
      }
      if contour["closed"].bool { path.closeSubpath() }
    }
    paths[key] = path
    return path
  }

  private func text(_ kind: Payload, in rect: CGRect, color: UIColor) {
    let size = kind["size"].value
    let weight = kind["weight"].int
    let bold = weight >= 600
    let italic = kind["italic"].bool
    let family = kind["family"].text
    let font: UIFont
    if family == "system-ui" {
      font = UIFont.systemFont(ofSize: size, weight: bold ? .bold : .regular)
    } else {
      let descriptor = UIFontDescriptor(fontAttributes: [.family: family])
      var traits = UIFontDescriptor.SymbolicTraits()
      if bold { traits.insert(.traitBold) }
      if italic { traits.insert(.traitItalic) }
      let chosen = descriptor.withSymbolicTraits(traits) ?? descriptor
      font = UIFont(descriptor: chosen, size: size)
    }
    let attrs: [NSAttributedString.Key: Any] = [
      .font: font, .foregroundColor: color, .kern: kind["tracking"].value,
    ]
    let line = kind["line_height"].value * size
    for (index, content) in kind["text"].text.components(separatedBy: "\n").enumerated() {
      let string = content as NSString
      let baseline = (CGFloat(index) + 0.5) * line + size * 0.32
      guard baseline - font.ascender <= rect.maxY else { break }
      let remaining = rect.width - string.size(withAttributes: attrs).width
      let x: CGFloat =
        switch kind["align"].text {
        case "end": remaining
        case "center": remaining / 2
        default: 0
        }
      string.draw(at: CGPoint(x: x, y: baseline - font.ascender), withAttributes: attrs)
    }
  }

  private func paint(_ context: CGContext, _ node: Payload, in rect: CGRect, board: Board) {
    let shape = shape(node, rect)
    if node["fill"].exists {
      let start = UIColor(rgb: board.rgb(node["fill"]))
      let g = node["gradient"]
      if g.exists,
        let gradient = CGGradient(
          colorsSpace: canvasSpace,
          colors: [start.cgColor, UIColor(rgb: board.rgb(g["end"])).cgColor] as CFArray,
          locations: [0, 1])
      {
        context.saveGState()
        context.addPath(shape)
        context.clip(using: .evenOdd)
        let middle = rect.centerPoint
        let options: CGGradientDrawingOptions = [.drawsBeforeStartLocation, .drawsAfterEndLocation]
        if g["radial"].bool {
          context.translateBy(x: middle.x, y: middle.y)
          context.scaleBy(x: rect.width, y: rect.height)
          context.drawRadialGradient(
            gradient, startCenter: .zero, startRadius: 0, endCenter: .zero, endRadius: 0.5,
            options: options)
        } else {
          let angle = g["angle"].value * .pi / 180
          let length = (abs(cos(angle)) * rect.width + abs(sin(angle)) * rect.height) / 2
          let vector = CGPoint(x: cos(angle) * length, y: sin(angle) * length)
          context.drawLinearGradient(
            gradient, start: middle - vector, end: middle + vector, options: options)
        }
        context.restoreGState()
      } else {
        context.setFillColor(start.cgColor)
        context.addPath(shape)
        context.fillPath(using: .evenOdd)
      }
    }
    let stroke = node["stroke"]
    if stroke.exists {
      context.setStrokeColor(UIColor(rgb: board.rgb(stroke["ink"])).cgColor)
      context.setLineWidth(stroke["width"].value)
      context.setLineJoin(.round)
      context.setLineCap(.round)
      context.addPath(shape)
      context.strokePath()
    }
  }
  private func layer(
    _ context: CGContext, _ studio: Studio, _ node: Payload, origin: CGPoint, preview: DragPreview?,
    flat: Bool
  ) {
    guard !node["hidden"].bool, node["opacity"].value > 0 else { return }
    let original = node.frame
    guard original.width > 0, original.height > 0 else { return }
    let frame =
      preview?.ids.contains(node.id) == true
      ? (preview?.frame(original, parent: origin) ?? original) : original
    let rect = CGRect(origin: .zero, size: original.size)
    context.saveGState()
    context.translateBy(x: frame.midX, y: frame.midY)
    context.rotate(by: node["rotation"].value * .pi / 180)
    context.scaleBy(x: frame.width / original.width, y: frame.height / original.height)
    context.translateBy(x: -rect.midX, y: -rect.midY)
    let shadow = node["shadow"]
    let alpha = node["opacity"].value
    if shadow.exists {
      let color = UIColor(rgb: studio.board.rgb(shadow["ink"])).withAlphaComponent(
        shadow["opacity"].value)
      let scale = hypot(context.ctm.a, context.ctm.c)
      let off = shadow["offset"].point
      context.setShadow(
        offset: CGSize(width: off.x * scale, height: off.y * scale),
        blur: shadow["blur"].value * scale, color: color.cgColor)
    }
    if alpha < 1 || shadow.exists {
      context.setAlpha(alpha)
      context.beginTransparencyLayer(auxiliaryInfo: nil)
    }
    if node["clip"].bool || node.kind == "text" || node.kind == "image" {
      let radius = min(node["radius"].value, rect.width / 2, rect.height / 2)
      context.addPath(
        CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil))
      context.clip()
    }
    let childOrigin = origin + original.origin
    if node.garment && !flat {
      garment(studio, node, in: rect, origin: childOrigin, preview: preview).draw(in: rect)
    } else {
      if !node.garment {
        switch node.kind {
        case "text":
          if node["fill"].exists {
            text(node["kind"], in: rect, color: UIColor(rgb: studio.board.rgb(node["fill"])))
          }
        case "image":
          studio.media[node["kind"]["data_uri"].text]?.draw(in: rect)
        default:
          if node["fill"].exists || node["stroke"].exists {
            paint(context, node, in: rect, board: studio.board)
          }
        }
      }
      for child in node.children {
        layer(context, studio, child, origin: childOrigin, preview: preview, flat: flat)
      }
    }
    if alpha < 1 || shadow.exists { context.endTransparencyLayer() }
    context.restoreGState()
  }

  // The source layers never change when showing the textile preview.
  // Only this offscreen render is displaced and shaded by the fabric.
  private func garment(
    _ studio: Studio, _ node: Payload, in rect: CGRect, origin: CGPoint, preview: DragPreview?
  ) -> UIImage {
    if preview == nil, let image = clothing[node.id] { return image }
    let hoodie = node["product"].text == "hoodie"
    let original = UIImage(named: hoodie ? "hoodie" : "tee")
    let format = UIGraphicsImageRendererFormat()
    format.scale = min(1, (preview == nil ? 1400 : 760) / max(rect.width, rect.height))
    format.opaque = false
    let renderer = UIGraphicsImageRenderer(size: rect.size, format: format)
    var graphic = renderer.image { ctx in
      for child in node.children {
        layer(ctx.cgContext, studio, child, origin: origin, preview: preview, flat: true)
      }
    }
    if let image = graphic.cgImage, let material = original?.cgImage {
      let art = CIImage(cgImage: image)
      let fabric = CIImage(cgImage: material).transformed(
        by: CGAffineTransform(
          scaleX: CGFloat(image.width) / CGFloat(material.width),
          y: CGFloat(image.height) / CGFloat(material.height)))
      let folds = fabric.applyingFilter(
        "CIColorMatrix",
        parameters: [
          "inputRVector": CIVector(x: 0.4, y: 0, z: 0, w: 0),
          "inputGVector": CIVector(x: 0, y: 0.48, z: 0, w: 0),
          "inputBiasVector": CIVector(x: 0.20, y: 0.16, z: 0, w: 0),
        ])
      let bent = art.applyingFilter(
        "CIDisplacementDistortion",
        parameters: [
          "inputDisplacementImage": folds, kCIInputScaleKey: CGFloat(image.width) * 0.026,
        ])
      if let output = Self.effects.createCGImage(bent, from: art.extent) {
        graphic = UIImage(cgImage: output)
      }
    }
    let prepared = renderer.image { ctx in
      let ink = node["fill"]
      let color = ink.exists ? UIColor(rgb: studio.board.rgb(ink)) : .white
      color.setFill()
      ctx.fill(rect)
      graphic.draw(in: rect)
      original?.draw(in: rect, blendMode: .multiply, alpha: 1)
      original?.draw(in: rect, blendMode: .screen, alpha: 0.08)
      original?.draw(in: rect, blendMode: .destinationIn, alpha: 1)
    }
    if preview == nil { clothing[node.id] = prepared }
    return prepared
  }
}
