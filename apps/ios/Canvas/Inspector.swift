import SwiftUI
import UniformTypeIdentifiers

struct DesignList: View {
  @Bindable var s: Studio
  @State private var pickingPDF = false
  private func collection(_ item: Item) -> Item? {
    var next: Item? = item
    while let parent = next {
      if parent.node["collection"].exists { return parent }
      next = parent.parent.flatMap { s.board.items[$0] }
    }
    return nil
  }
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
        if let root = collection(item) { SurfacePanel(s: s, root: root.node, selected: item.id) }
        Properties(s: s, node: item.node).id(item.id)
      }
    } else {
      PanelSection("Add product") {
        VStack(spacing: 0) { PresetList(s: s) }
        Button("Import PDF", systemImage: "doc.badge.plus") { pickingPDF = true }
          .fileImporter(isPresented: $pickingPDF, allowedContentTypes: [.pdf]) { result in
            Task {
              do {
                let url = try result.get()
                let asset = try await Task.detached { try BrandAsset(url: url) }.value
                let item = try await asset.attachment(s.media, s.room?.client)
                if s.edit(["op": "import_pdf", "asset": item]) != nil {
                  s.prepareMedia()
                  s.fit(selected: true)
                }
              } catch { s.issue(error) }
            }
          }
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
private struct SurfacePanel: View {
  let s: Studio
  let root: Payload
  let selected: Int
  @State private var presenting = false
  @State private var position = 0
  private var frames: [Payload] {
    root.children.filter { $0["product"].text == root["collection"].text }
  }
  private var visible: [Payload] {
    frames.filter { !$0["hidden"].bool && !$0["surface"]["skipped"].bool }
  }
  private var active: Int? {
    var id = selected
    while let parent = s.board.items[id]?.parent {
      if parent == root.id { return id }
      id = parent
    }
    return nil
  }
  private func change(_ edit: Fields) {
    if s.edit(["op": "surface", "root": root.id, "edit": edit]) != nil,
      edit["action"] as? String != "update"
    {
      s.fit(selected: true)
    }
  }
  private func add() {
    var edit: Fields = ["action": "add"]
    if let active { edit["after"] = active }
    change(edit)
  }
  private func details(_ f: Payload, _ index: Int) -> some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Button("Earlier", systemImage: "arrow.left") {
          change(["action": "move", "id": f.id, "index": index - 1])
        }.disabled(index == 0)
        Spacer()
        Button("Later", systemImage: "arrow.right") {
          change(["action": "move", "id": f.id, "index": index + 1])
        }.disabled(index + 1 == frames.count)
        Spacer()
        Button("Duplicate", systemImage: "plus.square.on.square") {
          change(["action": "duplicate", "id": f.id])
        }
        Spacer()
        Button("Reuse layout", systemImage: "rectangle.3.group") {
          change(["action": "add", "after": f.id, "template": f.id])
        }
        Spacer()
        Button("Remove", systemImage: "trash", role: .destructive) {
          change(["action": "remove", "id": f.id])
        }.disabled(frames.count < 2)
      }.labelStyle(.iconOnly).buttonStyle(.borderless)
      Toggle(
        "Skip in presentation and PDF",
        isOn: Binding(
          get: { f["surface"]["skipped"].bool },
          set: { change(["action": "update", "id": f.id, "skipped": $0]) }))
      if root["collection"].text == "deck" {
        TextField("Section", text: binding(f, "section"))
        TextField("Speaker notes", text: binding(f, "notes"), axis: .vertical).lineLimit(2...6)
        Picker("Transition", selection: binding(f, "transition")) {
          Text("Cut").tag("cut")
          Text("Fade").tag("fade")
          Text("Push").tag("push")
        }
      }
    }.textFieldStyle(.roundedBorder)
  }
  private func binding(_ f: Payload, _ key: String) -> Binding<String> {
    Binding(
      get: {
        f["surface"][key].exists ? f["surface"][key].text : (key == "transition" ? "cut" : "")
      },
      set: { value in
        _ = s.edit(
          [
            "op": "surface", "root": root.id,
            "edit": ["action": "update", "id": f.id, key: value] as Fields,
          ], grouping: "\(f.id).\(key)")
      })
  }
  var body: some View {
    PanelSection(root.name, extra: "plus", action: add) {
      ScrollView(.horizontal) {
        LazyHStack {
          ForEach(frames) { f in
            Button {
              s.select(f.id)
              s.fit(selected: true)
            } label: {
              VStack {
                if let img = ScenePainter().thumbnail(s, source: f.id) {
                  Image(uiImage: img).resizable().scaledToFit().frame(width: 84, height: 54)
                }
                Text(f.name).font(.caption).lineLimit(1)
              }.frame(width: 88).padding(6).background(
                active == f.id ? Color.accentColor.opacity(0.14) : Color.clear,
                in: .rect(cornerRadius: 10)
              ).opacity(f["surface"]["skipped"].bool ? 0.5 : 1)
            }.buttonStyle(.plain)
          }
        }
      }.frame(height: 98)
      if let index = frames.firstIndex(where: { $0.id == active }) { details(frames[index], index) }
      HStack {
        Button("Overview") {
          s.select(root.id)
          s.fit(selected: true)
        }
        Spacer()
        Button("Arrange") { change(["action": "arrange"]) }
        Spacer()
        Button("Present") {
          position = 0
          presenting = true
        }.disabled(visible.isEmpty)
      }
    }.fullScreenCover(isPresented: $presenting) {
      VStack {
        TabView(selection: $position) {
          ForEach(Array(visible.enumerated()), id: \.element.id) { i, f in
            if abs(i - position) <= 1,
              let image = try? ScenePainter().render(
                s, selection: [f.id], scale: min(1, 2048 / max(f.frame.width, f.frame.height)))
            {
              Image(uiImage: image).resizable().scaledToFit().tag(i)
            } else {
              Color.black.tag(i)
            }
          }
        }.tabViewStyle(.page(indexDisplayMode: .never))
        HStack {
          Button("Previous", systemImage: "chevron.left") { position -= 1 }.disabled(position == 0)
          Text("\(position+1) / \(visible.count)")
          Button("Next", systemImage: "chevron.right") { position += 1 }.disabled(
            position + 1 >= visible.count)
          Button("Close", systemImage: "xmark") { presenting = false }
        }.labelStyle(.iconOnly).buttonStyle(.bordered).padding()
      }.background(Color.black.ignoresSafeArea()).preferredColorScheme(.dark)
    }
  }
}
