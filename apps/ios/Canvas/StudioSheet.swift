import SwiftUI

struct StudioSheet: View {
  @Bindable var s: Studio
  let kind: FormKind
  @Environment(Library.self) private var library
  private var title: String {
    switch kind {
    case .layers: "Layers & assets"
    case .design: "Inspector"
    case .guide: "Design guide"
    case .rename: "Rename project"
    case .text: "Edit text"
    case .products: "Add product"
    case .comment: s.pin.thread == nil ? "Leave a comment" : "Comment"
    case .logo: "New logo variant"
    case .rule: "New brand rule"
    case .colors: "Brand colors"
    case .sync: "Cloud sync"
    case .export: "Export"
    case .history: "Version history"
    case .profile: "Agent profile"
    case .account: "Cloud account"
    }
  }
  private var compact: Bool {
    [
      .layers, .design, .products, .comment, .rename, .text, .logo, .colors, .sync, .export,
      .history, .profile,
    ].contains(kind)
  }
  private var problem: Binding<Bool> {
    Binding(
      get: { s.error != nil || library.failure != nil },
      set: {
        if !$0 {
          s.error = nil
          library.failure = nil
        }
      })
  }
  var body: some View {
    NavigationStack {
      content
        .disabled(library.busy)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
          ToolbarItem(placement: .cancellationAction) {
            Button("Close", systemImage: "xmark") { s.sheet = nil }
          }
          if library.busy { ToolbarItem(placement: .confirmationAction) { ProgressView() } }
        }
        .alert("Agent Canvas", isPresented: problem) {
          Button("OK", role: .cancel) {}
        } message: {
          Text(s.error ?? library.failure ?? "")
        }
    }
    .presentationDetents(compact ? [.medium, .large] : [.large])
    .interactiveDismissDisabled(library.busy)
  }
  @ViewBuilder private var content: some View {
    switch kind {
    case .layers: Panel(s: s, side: .leading)
    case .design: Panel(s: s, side: .trailing)
    case .guide, .rename, .text: TextForm(s: s, kind: kind)
    case .products:
      ScrollView {
        VStack(spacing: 2) { PresetList(s: s) }.padding(.horizontal, 12)
      }.background(Color(uiColor: .secondarySystemGroupedBackground))
    case .comment: CommentForm(s: s)
    case .rule: RuleForm(s: s)
    case .logo: LogoForm(s: s)
    case .colors: ColorForm(s: s)
    case .sync: SyncForm(s: s)
    case .export: ExportForm(s: s)
    case .history: HistoryForm(s: s)
    case .profile:
      if let a = s.currentAgent { ProfileForm(s: s, agent: a) }
    case .account: AccountForm(s: s)
    }
  }
}

private struct TextForm: View {
  let s: Studio
  let kind: FormKind
  @State private var value = ""
  @State private var initial: String?
  @State private var selected: Int?
  @FocusState private var editing: Bool
  var body: some View {
    Form {
      if kind == .rename {
        TextField("Project name", text: $value).autocorrectionDisabled().focused($editing).onSubmit
        { save() }
      } else {
        Section {
          TextEditor(text: $value).focused($editing)
            .font(kind == .guide ? .system(.body, design: .monospaced) : .body)
            .frame(minHeight: kind == .guide ? 280 : 130)
        } header: {
          Text(kind == .guide ? "DESIGN.md" : "Content")
        }
      }
    }
    .toolbar {
      ToolbarItem(placement: .confirmationAction) {
        Button("Save") { save() }.disabled(
          kind == .rename && value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
      }
    }
    .onAppear {
      guard initial == nil else { return }
      selected = s.primary?.id
      value = current
      initial = value
      editing = kind != .guide
    }
  }
  private var current: String {
    if kind == .rename { return s.doc.name }
    if kind == .text {
      return selected.flatMap { s.board.items[$0]?.node["kind"]["text"].text } ?? ""
    }
    return s.doc["design_md"].text
  }
  private func save() {
    guard current == initial else {
      s.error = "This content changed on another device. Reopen it before saving."
      return
    }
    var saved = false
    if kind == .rename {
      saved =
        s.edit(["op": "name", "name": value.trimmingCharacters(in: .whitespacesAndNewlines)]) != nil
    } else if kind == .text, let selected {
      saved = s.apply("set_text", ["id": selected, "text": value])
    } else if kind == .guide {
      saved = s.apply("set_design_guide", ["markdown": value])
    }
    if saved { s.sheet = nil }
  }
}

private struct ProfileForm: View {
  let s: Studio
  let agent: Payload
  @State private var name = ""
  @State private var seed = 0
  var body: some View {
    Form {
      HStack {
        Spacer()
        VStack(spacing: 6) {
          AgentPortrait(seed: seed, side: 90, animated: true)
          Button("New appearance", systemImage: "shuffle") {
            seed = Int.random(in: 0...4_294_967_295)
          }
        }
        Spacer()
      }.listRowBackground(Color.clear)
      TextField("Name", text: $name)
    }
    .onAppear {
      name = agent.name
      seed = agent["avatar"].int
    }
    .toolbar {
      ToolbarItem(placement: .confirmationAction) {
        Button("Save") {
          let settings: Fields = [
            "op": "configure", "agent": agent.id,
            "name": name.trimmingCharacters(in: .whitespacesAndNewlines),
          ]
          let avatar = Engine.apply("set_avatar", ["id": agent.id, "seed": seed])
          if s.edit([settings, avatar]) != nil { s.sheet = nil }
        }.disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
      }
    }
  }
}

private struct CommentForm: View {
  @Bindable var s: Studio
  @State private var message = ""
  @FocusState private var typing: Bool
  private var thread: (agent: Payload, note: Payload, index: Int)? { s.selectedThread }
  private var resolved: Bool { thread?.note["pin"]["resolved"].bool == true }
  private var target: Payload? { thread?.agent ?? s.doc.agents.first { $0.id == s.pin.agent } }
  var body: some View {
    Form {
      if let thread {
        Section(thread.agent.name) {
          NoteBubble(
            s: s, agent: thread.agent, note: thread.note, index: thread.index, inThread: true)
        }
        if let id = s.pin.thread {
          Button(resolved ? "Reopen" : "Resolve", systemImage: "checkmark.circle") {
            if s.apply("resolve_comment", ["id": id, "resolved": !resolved]) { s.sheet = nil }
          }
        }
      } else if s.pin.thread != nil {
        Text("This comment is no longer in the project.")
      } else if !s.doc.agents.isEmpty {
        Picker("Agent", selection: $s.pin.agent) {
          ForEach(s.doc.agents) { a in Text(a.name).tag(Optional(a.id)) }
        }
      }
      if !resolved && (s.pin.thread == nil || thread != nil) {
        Section {
          TextField(
            thread == nil ? "Comment on this spot…" : "Reply…", text: $message, axis: .vertical
          )
          .lineLimit(2...5).focused($typing).accessibilityIdentifier("comment.text")
        } footer: {
          if s.room == nil {
            Text("Saved on this device. Save the project to cloud to send the comment to an agent.")
          } else if target?.local == true {
            Text("Open this conversation on Mac to run your ChatGPT model.")
          }
        }
      }
    }
    .onAppear { typing = s.pin.thread == nil }
    .toolbar {
      if !resolved {
        ToolbarItem(placement: .confirmationAction) {
          Button("Post", systemImage: "arrow.up") {
            if s.pin.thread == nil || thread != nil {
              _ = s.post(message, to: s.pin.agent, on: s.pin.point, reply: s.pin.thread != nil)
            }
          }.disabled(message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
      }
    }
  }
}
private struct LogoForm: View {
  let s: Studio
  @State private var family = ""
  @State private var variant = "Primary"
  var body: some View {
    Form {
      if !s.selection.isEmpty {
        ArtworkPreview(s: s, selection: s.selection)
        if !s.doc["logos"].array.isEmpty {
          Menu("Use existing family") {
            ForEach(s.doc["logos"].array) { item in
              Button(item.name) {
                family = item.name
                variant = ""
              }
            }
          }
        }
        TextField("Logo family", text: $family)
        TextField("Variant", text: $variant)
        Button("Create variant") {
          if s.edit(["op": "make_logo", "family": family, "variant": variant]) != nil {
            s.openPanel(.assets, asSheet: false)
            s.sheet = nil
          }
        }.disabled(family.isEmpty || variant.isEmpty)
      } else {
        Text("Select one or more layers to create a linked logo variant.")
      }
    }
  }
}

private struct ColorForm: View {
  let s: Studio
  @State private var name = ""
  @State private var color = Color.blue
  var body: some View {
    Form {
      Section("Swatches") {
        ForEach(s.doc["swatches"].array) { item in
          ColorPicker(
            selection: Binding(
              get: { Color(uiColor: UIColor(rgb: item["rgb"].int)) },
              set: { picked in
                if let value = UIColor(picked).rgb {
                  s.apply("set_swatch", ["id": item.id, "rgb": value])
                }
              }), supportsOpacity: false
          ) {
            HStack {
              Text(item.name)
              Text(String(format: "#%06X", item["rgb"].int)).font(.footnote.monospaced())
                .foregroundStyle(.secondary)
            }
          }.swipeActions {
            Button("Delete", role: .destructive) { s.edit(["op": "remove_color", "id": item.id]) }
          }
        }
      }
      Section("Add color") {
        TextField("Color name", text: $name)
        ColorPicker("Color", selection: $color, supportsOpacity: false)
        Button("Add swatch") {
          if let rgb = UIColor(color).rgb,
            s.edit(["op": "add_color", "name": name, "rgb": rgb]) != nil
          {
            name = ""
          }
        }.disabled(name.isEmpty)
      }
    }
  }
}
