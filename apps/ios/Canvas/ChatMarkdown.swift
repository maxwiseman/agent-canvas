import SwiftUI

/// Match native and web chat formatting without parsing HTML or downloading media.
struct ChatMarkdown: View, Equatable {
  let text: String

  static func inline(_ runs: [Payload]) -> AttributedString {
    var result = AttributedString()
    for run in runs {
      var part = AttributedString(run["text"].text)
      var intent = InlinePresentationIntent()
      if run["strong"].bool { intent.insert(.stronglyEmphasized) }
      if run["italic"].bool { intent.insert(.emphasized) }
      if run["strike"].bool { intent.insert(.strikethrough) }
      if run["code"].bool {
        intent.insert(.code)
        part.backgroundColor = Color.primary.opacity(0.08)
      }
      part.inlinePresentationIntent = intent
      if run["url"].exists { part.link = URL(string: run["url"].text) }
      result.append(part)
    }
    return result
  }

  var body: some View {
    if let blocks = try? Engine.perform(nil, ["type": "markdown", "text": text])["blocks"].array {
      VStack(alignment: .leading, spacing: 9) {
        ForEach(blocks.indices, id: \.self) { index in
          let block = blocks[index]
          HStack(alignment: .firstTextBaseline, spacing: 7) {
            if block["indent"].int > 0 {
              Text(block["marker"].text).foregroundStyle(.secondary).frame(minWidth: 14)
            }
            content(block)
          }
          .padding(.leading, CGFloat(max(0, block["indent"].int - 1)) * 16)
          .padding(.leading, block["quote"].bool ? 12 : 0)
          .overlay(alignment: .leading) {
            if block["quote"].bool { Capsule().fill(.quaternary).frame(width: 3) }
          }
        }
      }.textSelection(.enabled)
    } else {
      Text(verbatim: text).textSelection(.enabled)
    }
  }

  @ViewBuilder private func content(_ b: Payload) -> some View {
    let rows = b["table"].array
    if b["divider"].bool {
      Divider()
    } else if !rows.isEmpty {
      ScrollView(.horizontal) {
        Grid(alignment: .leading, horizontalSpacing: 0, verticalSpacing: 0) {
          ForEach(rows.indices, id: \.self) { i in
            let row = rows[i].array
            if i != 0 { Divider() }
            GridRow {
              ForEach(row.indices, id: \.self) { j in
                Text(Self.inline(row[j].array)).font(.subheadline).fontWeight(
                  i == 0 ? .semibold : .regular
                )
                .padding(.horizontal, 12).padding(.vertical, 7).frame(
                  maxWidth: 240, alignment: .leading)
              }
            }.background(i == 0 ? Color.primary.opacity(0.06) : .clear)
          }
        }
        .clipShape(RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.quaternary))
      }
    } else if b["code"].exists {
      VStack(alignment: .leading, spacing: 6) {
        if !b["code"].text.isEmpty {
          Text(b["code"].text).font(.caption).foregroundStyle(.secondary)
        }
        ScrollView(.horizontal) {
          Text(Self.inline(b["runs"].array)).font(.system(.callout, design: .monospaced))
        }
      }.padding(12).background(.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
    } else {
      let level = b["heading"].int
      Text(Self.inline(b["runs"].array)).font(
        level == 0
          ? .body
          : level == 1
            ? .title2.weight(.semibold) : level == 2 ? .title3.weight(.semibold) : .headline
      )
      .fixedSize(horizontal: false, vertical: true)
    }
  }
}
