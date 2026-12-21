import SwiftUI

struct Panel: View {
  enum Side { case leading, trailing, all }
  @Bindable var s: Studio
  let side: Side
  private var options: [Inspector] {
    switch side {
    case .leading: [.layers, .assets]
    case .trailing: [.design, .checks]
    case .all: Inspector.allCases
    }
  }
  private var selection: Binding<Inspector> {
    switch side {
    case .leading: $s.leading
    case .trailing: $s.trailing
    case .all: $s.panel
    }
  }
  var body: some View {
    VStack(spacing: 0) {
      Picker("Panel", selection: selection) {
        ForEach(options) { option in
          if side == .all {
            Image(systemName: option.icon).accessibilityLabel(option.title).tag(option)
          } else {
            Text(option.title).tag(option)
          }
        }
      }.pickerStyle(.segmented).padding(12)
      Divider()
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 0) {
          switch selection.wrappedValue {
          case .layers: LayerList(s: s)
          case .assets: AssetList(s: s)
          case .design: DesignList(s: s)
          case .checks: CheckList(s: s)
          }
        }.padding(.bottom, 22)
      }
      .id(selection.wrappedValue)
      .scrollDismissesKeyboard(.interactively)
    }
    .background(Color(uiColor: .secondarySystemGroupedBackground))
    .onAppear { if selection.wrappedValue == .checks { s.lint() } }
    .onChange(of: selection.wrappedValue) { _, next in
      s.activity()
      if next == .checks { s.lint() }
    }
  }
}

struct PanelSection<Content: View>: View {
  let title: String
  let extra: String?
  let action: (() -> Void)?
  let content: Content
  init(
    _ title: String, extra: String? = nil, action: (() -> Void)? = nil,
    @ViewBuilder content: () -> Content
  ) {
    self.title = title
    self.extra = extra
    self.action = action
    self.content = content()
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 5) {
      HStack(spacing: 4) {
        Text(title).font(.subheadline.bold()).lineLimit(2).accessibilityAddTraits(.isHeader)
        Spacer(minLength: 3)
        if let extra, let action {
          Button(action: action) {
            Image(systemName: extra).font(.system(size: 16, weight: .medium))
              .frame(width: 34, height: 34).contentShape(Circle())
          }.buttonStyle(.plain).accessibilityLabel("Manage " + title)
        }
      }.frame(minHeight: 34)
      content.font(.subheadline)
    }
    .padding(.horizontal, 13).padding(.vertical, 10).frame(maxWidth: .infinity, alignment: .leading)
    Divider()
  }
}

struct PresetList: View {
  let s: Studio
  var body: some View {
    ForEach(ProductPreset.all) { product in
      Button {
        s.addProduct(product.id)
      } label: {
        HStack(spacing: 9) {
          Image(systemName: product.icon).font(.system(size: 17, weight: .medium))
            .frame(width: 22, height: 22).foregroundStyle(.secondary)
          Text(product.name).font(.subheadline.weight(.medium)).lineLimit(1)
          Spacer(minLength: 0)
          Text(product.size).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(
            1)
        }
        .minimumScaleFactor(0.78).padding(11).frame(maxWidth: .infinity)
        .contentShape(.rect(cornerRadius: 11))
      }.buttonStyle(.plain).hoverEffect(.highlight).accessibilityIdentifier("preset." + product.id)
    }
  }
}

struct LayerList: View {
  @Bindable var s: Studio
  var body: some View {
    PanelSection(
      "Pages", extra: "plus", action: { if s.edit(["op": "add_page"]) != nil { s.fit() } }
    ) {
      ForEach(s.doc.pages) { page in
        Button {
          s.go(page.id)
        } label: {
          HStack(spacing: 8) {
            Image(systemName: "doc").frame(width: 20, height: 20)
            Text(page.name).lineLimit(1)
            Spacer(minLength: 0)
            if s.pageID == page.id {
              Image(systemName: "checkmark").foregroundStyle(Color.accentColor)
            }
          }.padding(10).frame(maxWidth: .infinity)
            .background(
              .primary.opacity(s.pageID == page.id ? 0.06 : 0),
              in: RoundedRectangle(cornerRadius: 10)
            )
            .contentShape(.rect)
        }.buttonStyle(.plain)
      }
    }
    PanelSection(
      "Layers", extra: s.multi ? "checkmark.circle.fill" : "checkmark.circle",
      action: { s.multi.toggle() }
    ) {
      if s.board.page.children.isEmpty {
        Button("Add a product", systemImage: "plus") { s.sheet = .products }
      } else {
        VStack(spacing: 1) {
          ForEach(s.board.page.children.reversed()) { node in LayerRow(s: s, node: node, level: 0) }
        }
      }
    }
  }
}

extension Payload {
  var layerIcon: String {
    switch kind {
    case "frame": "number"
    case "section": "square.dashed"
    case "text": "textformat"
    case "ellipse": "circle"
    case "image": "photo"
    case "component": "square.grid.2x2"
    case "instance": "diamond"
    case "group": "square.on.square"
    case "vector": "pencil.tip"
    case "line": "line.diagonal"
    default: "square"
    }
  }
}

struct LayerRow: View {
  let s: Studio
  let node: Payload
  let level: Int
  var body: some View {
    let selected = s.selection.contains(node.id)
    let active = selected || node["hidden"].bool || node["locked"].bool
    let open = s.expanded.contains(node.id)
    HStack(spacing: 0) {
      if !node.children.isEmpty {
        Button {
          if open { s.expanded.remove(node.id) } else { s.expanded.insert(node.id) }
        } label: {
          Image(systemName: open ? "chevron.down" : "chevron.right").font(
            .system(size: 10, weight: .semibold)
          )
          .frame(width: 24, height: 34).contentShape(.rect)
        }.accessibilityLabel((open ? "Collapse " : "Expand ") + node.name)
      } else {
        Color.clear.frame(width: level == 0 ? 24 : 6, height: 1)
      }
      Button {
        s.select(node.id, extend: s.multi)
        if !s.multi && s.sheet == .layers {
          s.sheet = nil
          s.fit(selected: true)
        }
      } label: {
        HStack(spacing: 6) {
          Image(systemName: node.layerIcon).frame(width: 19, height: 19).foregroundStyle(.secondary)
          Text(node.name).lineLimit(1).fontWeight(selected ? .semibold : .regular)
          Spacer(minLength: 4)
        }.frame(height: 34).contentShape(.rect)
      }.opacity(node["hidden"].bool ? 0.55 : 1)
      if active {
        toggle("locked", on: "lock", off: "lock.open", noun: "lock")
        toggle("hidden", on: "eye.slash", off: "eye", noun: "visibility")
      }
    }
    .buttonStyle(.plain)
    .padding(.leading, CGFloat(min(level, 3)) * 12)
    .padding(4)
    .background(
      selected ? Color.accentColor.opacity(0.14) : Color.clear,
      in: RoundedRectangle(cornerRadius: 11)
    )
    .contextMenu {
      Button("Show on canvas", systemImage: "scope") { s.reveal(node.id) }
      Button(node["locked"].bool ? "Unlock" : "Lock", systemImage: "lock") {
        s.set(node.id, "locked", !node["locked"].bool)
      }
      Button(node["hidden"].bool ? "Show" : "Hide", systemImage: "eye") {
        s.set(node.id, "hidden", !node["hidden"].bool)
      }
    }
    if open {
      ForEach(node.children.reversed()) { child in LayerRow(s: s, node: child, level: level + 1) }
    }
  }

  private func toggle(_ field: String, on: String, off: String, noun: String) -> some View {
    Button {
      s.set(node.id, field, !node[field].bool)
    } label: {
      Image(systemName: node[field].bool ? on : off)
        .font(.system(size: 14, weight: .medium))
        .frame(width: 34, height: 34).contentShape(.rect(cornerRadius: 7))
    }.hoverEffect(.highlight).accessibilityLabel("Toggle \(noun) for \(node.name)")
  }
}
struct AssetList: View {
  let s: Studio
  private var components: [Item] {
    let used = Set(s.doc["logos"].array.flatMap { $0["variants"].array.map { $0["source"].int } })
    return s.board.items.values.filter { $0.node.kind == "component" && !used.contains($0.id) }
      .sorted { $0.name < $1.name }
  }
  var body: some View {
    PanelSection("Brand") {
      Button("Design guide", systemImage: "book") { s.sheet = .guide }.frame(minHeight: 36)
      Button("Rules and checks", systemImage: "checkmark.seal") {
        s.openPanel(.checks, asSheet: s.sheet != nil)
      }.frame(minHeight: 36)
    }
    PanelSection("Logos", extra: "plus", action: { s.sheet = .logo }) {
      if s.doc["logos"].array.isEmpty {
        Text("Select artwork, then add it as a logo.").foregroundStyle(.secondary)
      }
      ForEach(s.doc["logos"].array) { family in
        Text(family.name).fontWeight(.medium).foregroundStyle(.secondary)
        ForEach(Array(family["variants"].array.enumerated()), id: \.offset) { _, variant in
          row(variant["source"].int, variant.name)
        }
      }
    }
    Palette(s: s)
    PanelSection("Components") {
      ForEach(components) { item in row(item.id, item.name) }
      Button("Create component", systemImage: "square.grid.2x2") {
        s.edit(["op": "wrap", "kind": ["type": "component"]])
      }.disabled(s.selection.isEmpty || s.locked).frame(minHeight: 36)
    }
  }
  /// Light artwork needs a dark tile, and dark artwork a light one.
  private func tile(_ id: Int) -> Color {
    func pale(_ node: Payload) -> Bool {
      (node["fill"].exists && UIColor.isPale(s.board.rgb(node["fill"])))
        || node.children.contains(where: pale)
    }
    if let node = s.board.items[id]?.node, pale(node) {
      return Color(uiColor: UIColor(rgb: 0x43444e))
    }
    return Color(uiColor: UIColor(rgb: 0xe2e2e6))
  }
  private func row(_ id: Int, _ label: String) -> some View {
    let _ = s.mediaVersion
    return HStack(spacing: 6) {
      Button {
        s.reveal(id)
      } label: {
        HStack(spacing: 8) {
          Group {
            if let image = ScenePainter().thumbnail(s, source: id) {
              Image(uiImage: image).resizable().scaledToFit().padding(4)
            } else {
              Image(systemName: "diamond")
            }
          }
          .frame(width: 36, height: 36)
          .background(tile(id), in: RoundedRectangle(cornerRadius: 8))
          Text(label).lineLimit(1)
          Spacer(minLength: 0)
        }.contentShape(.rect)
      }
      .accessibilityLabel("Show \(label) source")
      Button {
        s.place(id)
      } label: {
        Image(systemName: "plus").font(.system(size: 15, weight: .medium)).frame(
          width: 36, height: 36
        )
        .contentShape(.rect(cornerRadius: 8))
      }.hoverEffect(.highlight).accessibilityLabel("Place \(label)")
    }
    .padding(4).background(
      Color(uiColor: .label).opacity(0.045), in: RoundedRectangle(cornerRadius: 12)
    )
    .buttonStyle(.plain)
  }
}

struct Palette: View {
  let s: Studio
  var body: some View {
    PanelSection("Brand colors", extra: "slider.horizontal.3", action: { s.sheet = .colors }) {
      if s.doc["swatches"].array.isEmpty {
        Button("Add color", systemImage: "plus") { s.sheet = .colors }
      } else {
        LazyVGrid(
          columns: [GridItem(.adaptive(minimum: 38, maximum: 46), spacing: 8)], alignment: .leading,
          spacing: 8
        ) {
          ForEach(s.doc["swatches"].array) { swatch in
            Button {
              if s.selection.isEmpty {
                s.sheet = .colors
              } else {
                s.edit(s.selection.map { Engine.set($0, "fill", ["swatch": swatch.id]) })
              }
            } label: {
              RoundedRectangle(cornerRadius: 11).fill(
                Color(uiColor: UIColor(rgb: swatch["rgb"].int))
              )
              .overlay(RoundedRectangle(cornerRadius: 11).stroke(.secondary.opacity(0.3)))
              .aspectRatio(1, contentMode: .fit)
              .overlay {
                if s.primary?.node["fill"]["swatch"].int == swatch.id {
                  Image(systemName: "checkmark").fontWeight(.semibold)
                    .foregroundStyle(UIColor.isPale(swatch["rgb"].int) ? .black : .white)
                }
              }
            }.buttonStyle(.plain).accessibilityLabel(swatch.name).help(swatch.name)
          }
        }
      }
    }
  }
}
