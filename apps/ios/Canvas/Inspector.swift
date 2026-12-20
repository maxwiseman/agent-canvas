import SwiftUI

struct DesignList: View {
  @Bindable var s: Studio
  var body: some View {
    if let item = s.primary {
      PanelSection(
        s.selection.count == 1 ? item.name : "\(s.selection.count) layers", extra: "xmark",
        action: { s.select(nil) }
      ) {
        quickActions(item)
        if s.selection.count > 1 { multi }
        if item.locked {
          if item.node["locked"].bool {
            Button("Unlock", systemImage: "lock.open") { s.set(item.id, "locked", false) }
          } else {
            Text("Unlock or show this layer in Layers.").foregroundStyle(.secondary)
          }
        }
      }
      if s.selection.count == 1, !item.locked {
        Properties(s: s, node: item.node).id(item.id)
      }
    } else {
      PanelSection("Add product") {
        VStack(spacing: 0) { PresetList(s: s) }
      }
      PanelSection("Canvas") {
        Toggle("Dot grid", isOn: $s.showGrid)
        Toggle("Show comments", isOn: $s.showPins)
        if s.board.page.children.contains(where: \.garment) {
          Toggle("Flat apparel", isOn: $s.flat)
        }
      }
    }
    Palette(s: s)
    PanelSection("Export") {
      Button(
        s.selection.isEmpty ? "Export page" : "Export selection", systemImage: "square.and.arrow.up"
      ) { s.sheet = .export }
      .frame(maxWidth: .infinity, minHeight: 34)
    }
  }

  private func quickActions(_ item: Item) -> some View {
    HStack(spacing: 0) {
      Button("Duplicate", systemImage: "plus.square.on.square") { s.edit(["op": "duplicate"]) }
      Spacer()
      Menu {
        Button("Bring to front") { s.edit(["op": "order", "direction": "front"]) }
        Button("Bring forward") { s.edit(["op": "order", "direction": "forward"]) }
        Button("Send backward") { s.edit(["op": "order", "direction": "backward"]) }
        Button("Send to back") { s.edit(["op": "order", "direction": "back"]) }
      } label: {
        Label("Arrange", systemImage: "square.3.layers.3d")
      }
      Spacer()
      Menu {
        Button("New logo variant", systemImage: "seal") { s.sheet = .logo }
        Button("Create component", systemImage: "square.grid.2x2") {
          s.edit(["op": "wrap", "kind": ["type": "component"]])
        }
        Button("Group", systemImage: "square.on.square") {
          s.edit(["op": "wrap", "kind": ["type": "group"]])
        }
        if item.node.kind == "group" {
          Button("Ungroup", systemImage: "rectangle.on.rectangle.slash") {
            s.edit(["op": "ungroup"])
          }
        }
        Button("Lock", systemImage: "lock") { s.set(item.id, "locked", true) }
      } label: {
        Label("Layer actions", systemImage: "ellipsis.circle")
      }
      Spacer()
      Button("Delete", systemImage: "trash", role: .destructive) { s.edit(["op": "delete"]) }
    }
    .font(.body).labelStyle(.iconOnly).buttonStyle(.bordered).buttonBorderShape(.circle)
    .disabled(s.locked)
  }

  private var multi: some View {
    HStack {
      ForEach([true, false], id: \.self) { horizontal in
        Menu(horizontal ? "Horizontal" : "Vertical") {
          ForEach(["start", "center", "end"], id: \.self) { alignment in
            Button("Align " + alignment) {
              s.edit(["op": "align", "horizontal": horizontal, "alignment": alignment])
            }
          }
          Button("Distribute") { s.edit(["op": "distribute", "horizontal": horizontal]) }.disabled(
            s.selection.count < 3)
        }
      }
    }.frame(minHeight: 36).disabled(s.locked)
  }
}

private struct Properties: View {
  let s: Studio
  let node: Payload
  @State private var linked = false
  private var kind: Payload { node["kind"] }
  private var supportsLayout: Bool {
    ["frame", "group", "component", "section"].contains(node.kind)
  }

  var body: some View {
    position
    if node.kind == "text" { type }
    if node.kind == "instance" { instance }
    if supportsLayout { layout }
    if !["image", "instance", "line"].contains(node.kind) {
      PanelSection("Appearance") {
        color("fill", "Fill")
        color("stroke", "Stroke")
        if node["stroke"].exists {
          MetricField(title: "Width", number: node["stroke"]["width"].value) {
            patch("stroke", "width", $0)
          }
        }
        if supportsLayout { Toggle("Clip contents", isOn: toggle("clip")) }
      }
    }
  }
  private func toggle(_ key: String) -> Binding<Bool> {
    Binding(get: { node[key].bool }, set: { s.set(node.id, key, $0) })
  }
  private func patch(_ key: String, _ field: String, _ value: Any) {
    var data = node[key].fields
    if key == "kind" { data["type"] = nil }
    data[field] = value
    s.set(node.id, key == "kind" ? "type" : key, data)
  }
  private var position: some View {
    PanelSection(
      "Position", extra: linked ? "link" : "link.badge.plus", action: { linked.toggle() }
    ) {
      TextField(
        "Layer name",
        text: Binding(get: { node.name }, set: { if !$0.isEmpty { s.set(node.id, "name", $0) } })
      ).textFieldStyle(.roundedBorder)
      HStack {
        coordinate("x")
        coordinate("y")
      }
      HStack {
        coordinate("w")
        coordinate("h")
      }
      HStack {
        MetricField(title: "Angle", number: node["rotation"].value) {
          s.set(node.id, "rotation", $0)
        }
        MetricField(title: "Radius", number: node["radius"].value) { s.set(node.id, "radius", $0) }
      }
      MetricField(title: "Opacity %", number: node["opacity"].value * 100) {
        s.set(node.id, "opacity", $0 / 100)
      }
      if node.garment {
        Toggle("Flat artwork", isOn: Binding(get: { s.flat }, set: { s.flat = $0 }))
      }
    }.onAppear { linked = node.kind == "instance" || node.kind == "image" }
  }
  private func coordinate(_ key: String) -> some View {
    MetricField(title: key.uppercased(), number: node["bounds"][key].value) { value in
      guard let current = s.board.items[node.id]?.node else { return }
      var rect = current["bounds"].fields
      rect[key] = value
      if linked && key == "w" {
        rect["h"] = current.frame.height * value / max(0.01, current.frame.width)
      }
      if linked && key == "h" {
        rect["w"] = current.frame.width * value / max(0.01, current.frame.height)
      }
      s.apply(
        "set_bounds",
        ["id": node.id, "bounds": rect, "scale": linked && (key == "w" || key == "h")])
    }
  }

  private var type: some View {
    PanelSection("Typography", extra: "pencil", action: { s.sheet = .text }) {
      Button {
        s.sheet = .text
      } label: {
        Text(kind["text"].text.isEmpty ? "Edit text" : kind["text"].text).lineLimit(3)
          .multilineTextAlignment(.leading).frame(
            maxWidth: .infinity, minHeight: 32, alignment: .leading)
      }.buttonStyle(.plain)
      Menu {
        ForEach(UIFont.familyNames.sorted(), id: \.self) { family in
          Button(family) { patch("kind", "family", family) }
        }
      } label: {
        HStack {
          Text(kind["family"].text)
          Spacer()
          Image(systemName: "chevron.up.chevron.down")
        }.frame(minHeight: 32)
      }
      MetricField(title: "Size", number: kind["size"].value) { patch("kind", "size", $0) }
      Picker(
        "Weight",
        selection: Binding(get: { kind["weight"].int }, set: { patch("kind", "weight", $0) })
      ) {
        ForEach(
          Array(Set(Array(stride(from: 100, through: 900, by: 100)) + [kind["weight"].int]))
            .sorted(), id: \.self
        ) { Text("\($0)").tag($0) }
      }.pickerStyle(.menu)
      Toggle(
        "Italic", isOn: Binding(get: { kind["italic"].bool }, set: { patch("kind", "italic", $0) }))
      MetricField(title: "Tracking", number: kind["tracking"].value) {
        patch("kind", "tracking", $0)
      }
      MetricField(title: "Line height", number: kind["line_height"].value) {
        patch("kind", "line_height", $0)
      }
      alignment("kind")
    }
  }
  private func alignment(_ key: String) -> some View {
    Picker(
      "Alignment",
      selection: Binding(get: { node[key]["align"].text }, set: { patch(key, "align", $0) })
    ) {
      Image(systemName: "text.alignleft").tag("start")
      Image(systemName: "text.aligncenter").tag("center")
      Image(systemName: "text.alignright").tag("end")
    }.pickerStyle(.segmented)
  }
  private var layout: some View {
    let grid = node["layout"]
    return PanelSection("Auto layout") {
      if !grid.exists {
        Button("Apply auto layout", systemImage: "plus") { s.edit(["op": "auto_layout"]) }
      } else {
        Picker(
          "Flow",
          selection: Binding(get: { grid["flow"].text }, set: { patch("layout", "flow", $0) })
        ) {
          ForEach(["row", "column", "grid"], id: \.self) { Text($0.capitalized).tag($0) }
        }.pickerStyle(.segmented)
        MetricField(title: "Gap", number: grid["gap"].value) { patch("layout", "gap", $0) }
        MetricField(title: "Padding", number: grid["padding"].value) {
          patch("layout", "padding", $0)
        }
        if grid["flow"].text == "grid" {
          MetricField(title: "Columns", number: grid["columns"].value) {
            patch("layout", "columns", Int($0))
          }
        }
        alignment("layout")
        Toggle(
          "Hug contents",
          isOn: Binding(get: { grid["hug"].bool }, set: { patch("layout", "hug", $0) }))
        Button("Remove layout") { s.set(node.id, "layout", NSNull()) }
      }
    }
  }
  private var instance: some View {
    let source = kind["source"].int
    return PanelSection("Instance") {
      if let logo = s.doc["logos"].array.first(where: {
        $0["variants"].array.contains(where: { $0["source"].int == source })
      }) {
        Picker(
          logo.name,
          selection: Binding(
            get: { source }, set: { s.edit(["op": "switch_logo", "id": node.id, "source": $0]) })
        ) {
          ForEach(Array(logo["variants"].array.enumerated()), id: \.offset) { _, variant in
            Text(variant.name).tag(variant["source"].int)
          }
        }
      }
      Button("Show original") { s.reveal(source) }
      Button("Detach") { s.edit(["op": "detach", "id": node.id]) }
    }
  }
  private func color(_ field: String, _ name: String) -> some View {
    let data = node[field]
    let ink = field == "stroke" ? data["ink"] : data
    return HStack {
      Toggle(
        name,
        isOn: Binding(
          get: { data.exists },
          set: { on in
            if !on {
              s.set(node.id, field, NSNull())
            } else if field == "fill" {
              s.set(node.id, field, ["rgb": 0xdcdde5])
            } else {
              s.set(node.id, field, ["ink": ["rgb": 0x202024], "width": 2])
            }
          })
      ).toggleStyle(.switch)
      if data.exists {
        ColorPicker(
          name,
          selection: Binding(
            get: { Color(uiColor: UIColor(rgb: s.board.rgb(ink))) },
            set: { color in
              if let rgb = UIColor(color).rgb {
                if field == "fill" {
                  s.set(node.id, "fill", ["rgb": rgb])
                } else {
                  patch("stroke", "ink", ["rgb": rgb])
                }
              }
            }), supportsOpacity: false
        ).labelsHidden()
      }
    }
  }
}

struct MetricField: View {
  let title: String
  let number: CGFloat
  let commit: (CGFloat) -> Void
  @State private var text = ""
  @FocusState private var active: Bool
  private var display: String {
    Double(number).formatted(.number.grouping(.never).precision(.fractionLength(0...3)))
  }
  var body: some View {
    HStack(spacing: 5) {
      Text(title).foregroundStyle(.secondary).lineLimit(1).minimumScaleFactor(0.82)
      TextField(title, text: $text)
        .focused($active).multilineTextAlignment(.trailing).keyboardType(.numbersAndPunctuation)
        .monospacedDigit().lineLimit(1)
        .onAppear { text = display }
        .onSubmit { active = false }
        .onChange(of: number) { _, _ in if !active { text = display } }
        .onChange(of: active) { _, focus in
          if !focus {
            if text != display, let value = try? Double(text, format: .number, lenient: false),
              value.isFinite, abs(value) < 1e8
            {
              commit(CGFloat(value))
            }
            text = display
          }
        }
    }
    .padding(.horizontal, 9).frame(minHeight: 36)
    .background(.primary.opacity(0.055), in: RoundedRectangle(cornerRadius: 9))
  }
}
