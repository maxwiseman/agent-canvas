import SwiftUI

enum RuleType: String, CaseIterable, Identifiable {
  case logo_clear_space, logo_width, logo_proportions, required_logo
  case palette, linked_colors, minimum_text, typeface, contrast, within_frame, inset, required_layer
  case product_size, layout_step, no_empty_text, property, review
  var id: Self { self }
  var title: String {
    switch self {
    case .logo_clear_space: "Logo clear space"
    case .logo_width: "Minimum logo width"
    case .logo_proportions: "Logo proportions"
    case .required_logo: "Require a logo"
    case .palette: "Use brand colors"
    case .linked_colors: "Link colors to swatches"
    case .minimum_text: "Minimum type size"
    case .typeface: "Typeface"
    case .contrast: "Text contrast"
    case .within_frame: "Keep artwork in frame"
    case .inset: "Minimum inset"
    case .required_layer: "Required layer"
    case .product_size: "Product size"
    case .layout_step: "Spacing increment"
    case .no_empty_text: "No empty text"
    case .property: "Layer property"
    case .review: "Review instruction"
    }
  }
}

extension Payload {
  var ruleTitle: String {
    let c = self["spec"]["check"]
    guard let type = RuleType(rawValue: c["kind"].text) else { return c["kind"].text }
    switch type {
    case .review: return c["instruction"].text
    case .typeface: return c["family"].text
    case .required_layer: return "Include " + c["name"].text
    case .property:
      return [c["property"].text.capitalized, c["test"].text, c["value"].value.formatted()].joined(
        separator: " "
      ).replacingOccurrences(of: "_", with: " ")
    case .logo_clear_space:
      let unit = c["unit"].text
      return "\(type.title) · \(c["value"].value.formatted()) \(unit=="pixels" ? "px":"× "+unit)"
    case .product_size: return "\(type.title) · \(c["width"].int) × \(c["height"].int)"
    case .contrast: return "\(type.title) · \(c["ratio"].value.formatted())∶1"
    default:
      return c["px"].exists ? "\(type.title) · \(c["px"].value.formatted()) px" : type.title
    }
  }
}

struct CheckList: View {
  let s: Studio
  @State private var removing: Int?
  var body: some View {
    PanelSection("Brand rules", extra: "plus", action: { s.sheet = .rule }) {
      let issues = s.checks.reduce(0) { $0 + $1["issues"].int }
      Text("\(s.checks.count) enabled · \(issues) findings").foregroundStyle(.secondary)
      Text("Checks flag issues for review. You can ignore a finding on a specific layer.").font(
        .footnote
      ).foregroundStyle(.secondary)
      Button("Design guide", systemImage: "book") { s.sheet = .guide }.frame(minHeight: 36)
      Button("Add rule", systemImage: "plus") { s.sheet = .rule }.frame(minHeight: 36)
    }
    ForEach(s.doc["rules"].array) { rule in
      VStack(alignment: .leading, spacing: 9) {
        Toggle(
          isOn: Binding(
            get: { rule["enabled"].bool },
            set: { s.apply("enable_rule", ["id": rule.id, "enabled": $0]) })
        ) {
          Text(rule.ruleTitle).font(.subheadline.weight(.medium))
        }
        let spec = rule["spec"]
        if !spec["rationale"].text.isEmpty {
          Text(spec["rationale"].text).foregroundStyle(.secondary)
        }
        if let r = s.checks.first(where: { $0["rule"].int == rule.id }) {
          HStack(spacing: 4) {
            if spec["check"]["kind"].text == "review" {
              Label("Review manually", systemImage: "person")
            } else {
              Text("\(r["checked"].int) checked · \(r["skipped"].int) skipped")
            }
            Spacer()
            Button("Remove rule", systemImage: "trash", role: .destructive) { removing = rule.id }
              .labelStyle(.iconOnly)
              .frame(width: 30, height: 30)
          }.foregroundStyle(.secondary)
          ForEach(Array(r["examples"].array.enumerated()), id: \.offset) { _, finding in
            VStack(alignment: .leading, spacing: 6) {
              Button(finding.name, systemImage: "scope") { s.reveal(finding["layer"].int) }.font(
                .subheadline)
              Text(finding["expected"].text)
              Text(finding["actual"].text).foregroundStyle(.secondary)
              Button("Ignore here") {
                s.apply(
                  "ignore_here", ["rule": rule.id, "layer": finding["layer"].int, "reason": ""])
              }.buttonStyle(.bordered)
            }.padding(10).frame(maxWidth: .infinity, alignment: .leading)
              .background(.orange.opacity(0.10), in: RoundedRectangle(cornerRadius: 11))
          }
        } else {
          Button("Remove rule", role: .destructive) { removing = rule.id }
        }
        ForEach(
          Array(s.doc["exceptions"].array.filter { $0["rule"].int == rule.id }.enumerated()),
          id: \.offset
        ) { _, item in
          let name = s.board.items[item["layer"].int]?.name ?? "layer"
          Button("Restore on " + name, systemImage: "arrow.uturn.backward") {
            s.apply("restore_check", ["rule": rule.id, "layer": item["layer"].int])
          }
          if !item["reason"].text.isEmpty { Text(item["reason"].text).foregroundStyle(.secondary) }
        }
      }.font(.footnote)
        .padding(.horizontal, 14).padding(.vertical, 12)
        .confirmationDialog(
          "Remove this brand rule?",
          isPresented: Binding(get: { removing == rule.id }, set: { if !$0 { removing = nil } }),
          titleVisibility: .visible
        ) {
          Button("Remove", role: .destructive) { s.apply("remove_rule", ["id": rule.id]) }
        }
      Divider()
    }
  }
}

struct RuleForm: View {
  let s: Studio
  @State private var kind: RuleType = .logo_clear_space
  @State private var logo = 0
  @State private var value = 24.0
  @State private var unit = "pixels"
  @State private var width = 1200
  @State private var height = 1800
  @State private var label = ""
  @State private var property = "width"
  @State private var comparison = "at_least"
  @State private var product = ""
  @State private var layer = ""
  @State private var severity = "warning"
  @State private var reason = ""

  var body: some View {
    Form {
      Section {
        Picker("Check", selection: $kind) {
          ForEach(RuleType.allCases) { Text($0.title).tag($0) }
        }
        if kind.rawValue.contains("logo") {
          Picker("Logo", selection: $logo) {
            Text("Any logo").tag(0)
            ForEach(s.doc["logos"].array) { Text($0.name).tag($0.id) }
          }
        }
        details
      } footer: {
        Text("Agents can explain and ignore exceptions on individual layers.")
      }
      Section("Scope") {
        Picker("Product", selection: $product) {
          Text("All products").tag("")
          ForEach(ProductPreset.all) { Text($0.name).tag($0.id) }
        }
        TextField("Layer name (optional)", text: $layer)
        Picker("Severity", selection: $severity) {
          Text("Warning").tag("warning")
          Text("Error").tag("error")
        }
        TextField("Why this matters", text: $reason, axis: .vertical).lineLimit(2...5)
      }
      Button("Add rule") { save() }
    }.onChange(of: kind) { _, next in
      label = next == .typeface ? "Helvetica Neue" : ""
      value = next == .contrast ? 4.5 : (next == .layout_step ? 8 : 24)
    }
  }

  @ViewBuilder private var details: some View {
    switch kind {
    case .logo_clear_space:
      number("Minimum space")
      Picker("Unit", selection: $unit) {
        Text("Pixels").tag("pixels")
        Text("× logo width").tag("width")
        Text("× logo height").tag("height")
      }
    case .property:
      Picker("Property", selection: $property) {
        ForEach(
          [
            "width", "height", "x", "y", "rotation", "radius", "opacity", "font_size",
            "font_weight", "tracking", "line_height", "gap", "padding", "stroke_width",
          ], id: \.self
        ) { metric in
          Text(metric.replacingOccurrences(of: "_", with: " ").capitalized).tag(metric)
        }
      }
      Picker("Comparison", selection: $comparison) {
        Text("At least").tag("at_least")
        Text("At most").tag("at_most")
        Text("Equals").tag("equal")
      }
      number("Value")
    case .logo_width, .minimum_text, .layout_step, .inset: number("Pixels")
    case .contrast: number("Minimum ratio")
    case .typeface: TextField("Font family", text: $label)
    case .review: TextField("Review instruction", text: $label, axis: .vertical).lineLimit(3...8)
    case .required_layer: TextField("Required layer name", text: $label)
    case .product_size:
      LabeledContent("Width") {
        TextField("Width", value: $width, format: .number).multilineTextAlignment(.trailing)
          .keyboardType(.numberPad)
      }
      LabeledContent("Height") {
        TextField("Height", value: $height, format: .number).multilineTextAlignment(.trailing)
          .keyboardType(.numberPad)
      }
    default: EmptyView()
    }
  }
  private func number(_ title: String) -> some View {
    LabeledContent(title) {
      TextField(title, value: $value, format: .number).keyboardType(.numbersAndPunctuation)
        .multilineTextAlignment(.trailing)
    }
  }
  private func save() {
    var check: Fields = ["kind": kind.rawValue]
    if kind.rawValue.contains("logo"), logo != 0 { check["logo"] = logo }
    switch kind {
    case .logo_clear_space:
      check["unit"] = unit
      check["value"] = value
    case .property:
      check["property"] = property
      check["test"] = comparison
      check["value"] = value
    case .logo_width, .minimum_text, .layout_step, .inset: check["px"] = value
    case .contrast: check["ratio"] = value
    case .typeface: check["family"] = label
    case .review: check["instruction"] = label
    case .required_layer: check["name"] = label
    case .product_size:
      check["width"] = width
      check["height"] = height
    default: break
    }
    var spec: Fields = ["check": check, "severity": severity, "rationale": reason]
    if !product.isEmpty { spec["product"] = product }
    if !layer.isEmpty { spec["layer"] = layer }
    if s.apply("add_rule", ["spec": spec]) {
      s.lint()
      s.panel = .checks
      s.trailing = .checks
      s.sheet = nil
    }
  }
}
