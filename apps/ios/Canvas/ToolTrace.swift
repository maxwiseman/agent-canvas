import SwiftUI

extension Payload {
  var canContinue: Bool {
    let legacy = "I kept the edits so far. I reached the run limit before finishing."
    let reply = self["pin"]["replies"].array.last
    return self["pause"].exists || self["answer"].text == legacy
      || (reply?["from_agent"].bool == true && reply?["text"].text == legacy)
  }

  var pauseCaption: String? {
    switch self["pause"]["reason"].text {
    case "budget": "Paused near the $1 estimate. Your changes are saved."
    case "steps": "Paused after a long sequence of tools. Your changes are saved."
    case "tokens": "Paused at the context limit. Your changes are saved."
    case "length": "The model ran out of room for its response. Your changes are saved."
    default: nil
    }
  }
}

/// Both replayed stream events and saved conversations contain only public tool summaries.
struct ToolTrace: View {
  let items: [Payload]
  let compact: Bool
  @State private var expanded = false

  var body: some View {
    if !items.isEmpty {
      let fold = items.count > (compact ? 3 : 4) ? items.count - (compact ? 1 : 2) : 0
      VStack(alignment: .leading, spacing: 0) {
        if fold > 0 {
          Button {
            expanded.toggle()
          } label: {
            HStack(spacing: 8) {
              Image(systemName: "ellipsis").frame(width: 18)
              Text(expanded ? "Show fewer calls" : "\(fold) earlier tool calls")
              Image(systemName: expanded ? "chevron.down" : "chevron.forward")
                .font(.caption2)
            }.frame(minHeight: 40).contentShape(.rect)
          }.buttonStyle(.plain)
        }
        ForEach((expanded ? 0 : fold)..<items.count, id: \.self) { i in
          ToolLine(item: items[i])
        }
      }
      .font(.subheadline)
      .foregroundStyle(.secondary)
      .accessibilityElement(children: .contain)
      .accessibilityLabel("Tool activity")
    }
  }
}

private struct ToolLine: View {
  let item: Payload
  @State private var expanded = false
  private var failed: Bool { item["status"].text == "failed" }
  private var running: Bool { item["status"].text == "running" }
  private var icon: String {
    switch item["tool"].text {
    case "inspect_canvas": "magnifyingglass"
    case "inspect_vector", "edit_vector": "point.topleft.down.to.point.bottomright.curvepath"
    case "preview_artwork": "photo"
    case "edit_layers": "square.3.layers.3d"
    case "design_product": "square.dashed"
    case "write_guide": "book"
    case "train_style": "graduationcap"
    case "change_avatar": "face.smiling"
    case "switch_logo": "square.on.square"
    default: "checklist"
    }
  }

  var body: some View {
    if running {
      label.foregroundStyle(.tint)
    } else {
      DisclosureGroup(isExpanded: $expanded) {
        HStack(spacing: 8) {
          Image(systemName: failed ? "exclamationmark.circle" : "checkmark.circle")
          Text(item["tool"].text).monospaced()
          Text(failed ? "Failed" : "Completed")
        }
        .font(.caption)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 6).padding(.leading, 12)
        .overlay(alignment: .leading) { Divider() }
        .padding(.leading, 9)
      } label: {
        label
      }.tint(.secondary)
    }
  }

  private var label: some View {
    HStack(spacing: 8) {
      if running {
        ProgressView().controlSize(.small).frame(width: 18)
      } else {
        Image(systemName: icon).frame(width: 18)
      }
      Text(item["title"].text).fixedSize(horizontal: false, vertical: true)
      if !item["detail"].text.isEmpty {
        Text(item["detail"].text).font(.caption).foregroundStyle(.secondary)
      }
    }
    .frame(minHeight: 40)
    .foregroundStyle(failed ? Color.red : running ? Color.accentColor : Color.secondary)
    .accessibilityElement(children: .combine)
  }
}
