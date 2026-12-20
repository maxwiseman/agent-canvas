import SwiftUI

struct Conversation: View {
  enum Mode { case full, tab, pane, pip }
  @Bindable var s: Studio
  let agent: Payload
  let mode: Mode
  @Environment(Library.self) private var library
  @State private var reference = false
  @State private var gaze = CGPoint.zero
  @FocusState private var typing: Bool
  private var pip: Bool { mode == .pip }
  private var canRun: Bool { s.room != nil && !agent.local }
  private var notes: [Payload] { agent["notes"].array }
  private var draft: Binding<String> {
    Binding(get: { s.drafts[agent.id] ?? "" }, set: { s.drafts[agent.id] = $0 })
  }
  private var context: Payload { s.primary?.node ?? s.board.page }
  private var active: Bool {
    s.room?.runs.values.contains(where: { $0.active && $0.agent == agent.id }) == true
  }

  var body: some View {
    GeometryReader { area in
      let split = area.size.width >= 815 && !pip
      HStack(spacing: 0) {
        VStack(spacing: pip ? 5 : 9) {
          header
          if !pip { models }
          if notes.isEmpty {
            welcome(roomy: area.size.height > 420)
          } else {
            transcript
          }
          composer
        }
        .padding(.horizontal, pip ? 10 : 15).padding(.top, pip ? 7 : 9).padding(
          .bottom, pip ? 10 : 12
        )
        .frame(maxWidth: 780).frame(maxWidth: .infinity)
        if reference && split {
          Divider()
          ReferencePane(s: s, close: { reference = false }).frame(
            width: min(315, area.size.width * 0.32))
        }
      }
      .popover(
        isPresented: Binding(get: { !split && reference }, set: { if !$0 { reference = false } })
      ) {
        NavigationStack {
          ReferencePane(s: s, close: { reference = false })
            .frame(idealWidth: 350, idealHeight: 560)
            .presentationDetents([.medium, .large])
        }
      }
      .onContinuousHover { phase in
        switch phase {
        case .active(let p):
          gaze = CGPoint(x: 2 * p.x / area.size.width - 1, y: 2 * p.y / area.size.height - 1)
        case .ended: gaze = .zero
        }
      }
    }
    .background(pip ? Color.clear : Color(uiColor: .systemBackground))
    .onChange(of: agent.id) { _, _ in reference = false }
  }

  private var header: some View {
    HStack(spacing: 2) {
      if !pip && mode != .tab {
        Button {
          s.openAgent(nil)
        } label: {
          Image(systemName: "chevron.backward").frame(width: 32, height: 38).contentShape(.rect)
        }.accessibilityLabel("Back to canvas")
      }
      Menu {
        Button("Edit profile", systemImage: "person.crop.circle") { s.sheet = .profile }
        Divider()
        ForEach(s.doc.agents) { a in
          Button(
            a.name,
            systemImage: a.id == agent.id
              ? "checkmark" : (a.trainer ? "graduationcap" : "paintbrush")
          ) { s.openAgent(a.id, float: pip) }
        }
        Divider()
        Button("New designer", systemImage: "paintbrush") { s.addAgent(trainer: false) }
        Button("New trainer", systemImage: "graduationcap") { s.addAgent(trainer: true) }
      } label: {
        HStack(spacing: 6) {
          AgentPortrait(
            seed: agent["avatar"].int, side: pip ? 27 : 32, state: s.mood(agent),
            animated: active || pip, gaze: gaze)
          Text(agent.name).font(.headline).lineLimit(1)
          Image(systemName: "chevron.down").font(.caption2.bold()).foregroundStyle(.secondary)
        }.frame(minHeight: 36).contentShape(.rect)
      }.accessibilityIdentifier("chat.agent")
      Spacer(minLength: 3)
      if !pip {
        Button {
          reference.toggle()
        } label: {
          Image(systemName: "sidebar.right")
            .frame(width: 40, height: 40).contentShape(.rect)
            .foregroundStyle(reference ? Color.accentColor : Color.primary)
        }.accessibilityLabel("Design reference")
      }
      Button {
        s.openAgent(agent.id, float: !pip)
      } label: {
        Image(systemName: pip ? "arrow.up.left.and.arrow.down.right" : "pip.enter")
          .frame(width: 38, height: pip ? 34 : 40).contentShape(.rect)
      }.accessibilityLabel(pip ? "Expand chat" : "Float over canvas")
      if pip {
        Button {
          s.openAgent(nil)
        } label: {
          Image(systemName: "xmark").font(.subheadline).frame(width: 34, height: 34).contentShape(
            .rect)
        }.accessibilityLabel("Close floating chat")
      }
    }.buttonStyle(.plain).foregroundStyle(.primary)
  }

  @MainActor private static let catalog: [Payload] =
    (try? Engine.perform(nil, ["type": "models"])["models"].array) ?? []
  private var models: some View {
    let selected = agent["model"]["model"].text
    let modelName = Self.catalog.first { $0["id"].text == selected }?.name ?? selected
    return HStack(spacing: 7) {
      Menu {
        Section("Cloud") {
          ForEach(
            Self.catalog.filter { !$0["legacy"].bool || $0["id"].text == selected }, id: \.name
          ) { m in
            Button {
              s.edit([
                "op": "configure", "agent": agent.id,
                "model": ["provider": "cloud", "model": m["id"].text],
              ])
            } label: {
              if !agent.local && m["id"].text == selected {
                Label(m.name, systemImage: "checkmark")
              } else {
                Text(m.name)
              }
            }
          }
        }
        if agent.local { Section("ChatGPT on Mac") { Label(selected, systemImage: "checkmark") } }
      } label: {
        HStack(spacing: 5) {
          Text(modelName).lineLimit(1)
          Image(systemName: "chevron.down").font(.caption2)
        }.frame(minHeight: 32).contentShape(.rect)
      }.accessibilityLabel("Agent model, \(modelName)")
      Spacer(minLength: 0)
      if agent.local {
        Label("Runs on Mac", systemImage: "laptopcomputer")
      } else if let room = s.room {
        Button {
          s.sheet = .sync
        } label: {
          Label(room.status, systemImage: room.issue == nil ? "icloud" : "exclamationmark.icloud")
        }
      } else {
        save
      }
    }
    .font(.subheadline.weight(.medium)).foregroundStyle(.secondary).lineLimit(1).padding(
      .horizontal, 6)
  }

  private var save: some View {
    Button("Save to cloud", systemImage: "icloud.and.arrow.up") {
      if library.client == nil { s.sheet = .account } else { library.uploadCopy() }
    }.foregroundStyle(Color.accentColor)
  }

  @ViewBuilder private func welcome(roomy: Bool) -> some View {
    VStack(spacing: 12) {
      Spacer(minLength: 0)
      if roomy {
        AgentPortrait(
          seed: agent["avatar"].int, side: pip ? 54 : 96, state: s.mood(agent), animated: true,
          gaze: gaze)
        Text(agent.trainer ? "What should I learn?" : "What are we making?")
          .font(pip ? .headline : .title2.bold()).multilineTextAlignment(.center)
      }
      if agent.local {
        Text("This ChatGPT agent runs on your Mac. You can leave a note here.").font(.subheadline)
          .foregroundStyle(.secondary)
      } else if s.room == nil, roomy {
        Text(
          "Save to cloud to run \(agent.name). Until then, messages stay in this project as notes."
        )
        .font(.subheadline).foregroundStyle(.secondary).frame(maxWidth: 300)
        if pip { save }
      } else if agent.trainer && roomy {
        Text("Add feedback to the guide, then try a fresh design and check it against the rules.")
          .font(.subheadline).foregroundStyle(.secondary).frame(maxWidth: 300)
      }
      Spacer(minLength: 0)
    }.multilineTextAlignment(.center).frame(maxWidth: .infinity)
  }
  private var transcript: some View {
    ScrollViewReader { scroll in
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 18) {
          ForEach(Array(notes.enumerated()), id: \.offset) { i, note in
            NoteBubble(s: s, agent: agent, note: note, index: i, compact: pip)
          }
          Color.clear.frame(height: 1).id("end")
        }.padding(.horizontal, 3).padding(.vertical, 8)
      }
      .scrollDismissesKeyboard(.interactively)
      .defaultScrollAnchor(.bottom, for: .initialOffset)
      .defaultScrollAnchor(.bottom, for: .sizeChanges)
      .onChange(of: notes.count) { _, _ in scroll.scrollTo("end", anchor: .bottom) }
      .id(agent.id)
    }
  }

  private var composer: some View {
    VStack(alignment: .leading, spacing: 9) {
      TextField(
        canRun
          ? (agent.trainer ? "Leave feedback…" : "Message \(agent.name)…")
          : "Leave a project note…", text: draft, axis: .vertical
      )
      .lineLimit(1...(pip ? 3 : 6)).focused($typing)
      .padding(.horizontal, 6).padding(.top, 3).accessibilityIdentifier("chat.message")
      .onChange(of: draft.wrappedValue) { _, _ in s.activity() }
      HStack(spacing: 10) {
        HStack(spacing: 0) {
          role(false)
          role(true)
        }.padding(3).background(.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
        Spacer(minLength: 0)
        Menu {
          Section("Pages") {
            ForEach(s.doc.pages) { page in
              Button(page.name, systemImage: page.id == context.id ? "checkmark" : "doc") {
                s.reference(page.id)
              }
            }
          }
          Section("Layers") {
            ForEach(s.board.page.children.reversed()) { item in LayerMenu(s: s, node: item) }
          }
        } label: {
          HStack(spacing: 5) {
            Image(systemName: context.id == s.pageID ? "doc" : "square.3.layers.3d")
            Text(context.name).lineLimit(1)
            Image(systemName: "chevron.down").font(.caption2)
          }.font(.footnote.weight(.medium))
            .padding(.horizontal, 9).frame(height: 34).background(
              .primary.opacity(0.055), in: Capsule()
            )
            .contentShape(.capsule)
        }.foregroundStyle(.primary).accessibilityLabel("Reference, \(context.name)")
        let empty = draft.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        Button {
          if s.post(draft.wrappedValue, to: agent.id) {
            s.drafts[agent.id] = nil
            typing = false
          }
        } label: {
          Image(systemName: "arrow.up").font(.body.bold())
            .foregroundStyle(.white).frame(width: 35, height: 35)
            .background(empty ? Color.secondary.opacity(0.55) : Color.accentColor, in: Circle())
            .contentShape(Circle())
        }.disabled(empty).accessibilityLabel(canRun ? "Send" : "Save note")
      }
    }
    .padding(10)
    .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 22))
    .overlay(RoundedRectangle(cornerRadius: 22).stroke(.quaternary))
  }
  private func role(_ trainer: Bool) -> some View {
    let selected = agent.trainer == trainer
    return Button {
      if !selected { s.edit(["op": "configure", "agent": agent.id, "trainer": trainer]) }
    } label: {
      Image(systemName: trainer ? "graduationcap" : "paintbrush")
        .font(.system(size: 16, weight: .medium)).foregroundStyle(
          selected ? Color.primary : Color.secondary
        )
        .frame(width: 32, height: 32)
        .background(
          selected ? Color(uiColor: .systemBackground) : Color.clear,
          in: RoundedRectangle(cornerRadius: 9)
        )
        .contentShape(.rect)
    }.buttonStyle(.plain).accessibilityLabel(trainer ? "Trainer" : "Designer")
      .accessibilityAddTraits(selected ? [.isSelected] : [])
  }
}

private struct LayerMenu: View {
  let s: Studio
  let node: Payload
  var body: some View {
    if node.children.isEmpty {
      select
    } else {
      Menu(node.name) {
        select
        Divider()
        ForEach(node.children.reversed()) { child in LayerMenu(s: s, node: child) }
      }
    }
  }
  private var select: some View {
    Button(
      node.name, systemImage: s.selection.contains(node.id) ? "checkmark" : "square.3.layers.3d"
    ) {
      s.reference(node.id)
    }
  }
}

struct NoteBubble: View {
  let s: Studio
  let agent: Payload
  let note: Payload
  let index: Int
  var inThread = false
  var compact = false
  private var pin: Payload { note["pin"] }
  private var replies: [Payload] { pin["replies"].array }

  var body: some View {
    let run = s.room?.progress(agent.id, index)
    let active = run?.active == true
    let stream = run.flatMap { s.room?.streams[$0.id] }
    let paused = note.canContinue
    let unanswered = !note["answer"].exists && replies.last?["from_agent"].bool != true
    VStack(alignment: .leading, spacing: 12) {
      line(note["text"].text, fromAgent: false)
      if !inThread {
        HStack {
          Spacer()
          if pin.exists {
            Button(
              note["context"].text,
              systemImage: pin["resolved"].bool ? "checkmark.circle" : "mappin"
            ) {
              s.visitPin(note, agent: agent.id)
            }
          } else if let layer = s.board.items[note["layer"].int] {
            Button(layer.name, systemImage: layer.page == layer.id ? "doc" : "square.3.layers.3d") {
              s.reveal(layer.id)
            }
          } else {
            Label(note["context"].text, systemImage: "doc")
          }
        }.font(.caption).foregroundStyle(.secondary).padding(.top, -6)
      }
      ToolTrace(items: note["trace"].array + (stream?.trace ?? []), compact: compact || inThread)
      ForEach(Array(replies.enumerated()), id: \.offset) { _, reply in
        line(reply["text"].text, fromAgent: reply["from_agent"].bool)
      }
      if note["answer"].exists, !active || !paused {
        line(note["answer"].text, fromAgent: true)
      }
      if !active, let caption = note.pauseCaption {
        Text(caption).font(.subheadline).foregroundStyle(.secondary)
      }
      if let room = s.room, !agent.local, !pin["resolved"].bool, unanswered || paused {
        if active {
          if let stream, !stream.text.isEmpty {
            line(stream.text, fromAgent: true)
          } else {
            HStack {
              AgentPortrait(
                seed: agent["avatar"].int, side: 30, state: stream?.state ?? .inspect,
                animated: true)
              Text(stream?.activity ?? "Starting…").foregroundStyle(.secondary).font(.subheadline)
            }
          }
        } else {
          let label = paused ? "Continue" : (run == nil ? "Send to \(agent.name)" : "Try again")
          Button(label, systemImage: paused ? "play.circle" : "arrow.up.circle") {
            room.run(agent.id, index: index)
          }.font(.subheadline).disabled(room.conflict)
        }
      }
    }
  }
  @ViewBuilder private func line(_ text: String, fromAgent: Bool) -> some View {
    if fromAgent {
      ChatMarkdown(text: text).equatable().frame(maxWidth: .infinity, alignment: .leading)
    } else {
      HStack {
        Spacer(minLength: 24)
        Text(text).padding(.horizontal, 14).padding(.vertical, 10)
          .background(.primary.opacity(0.07), in: RoundedRectangle(cornerRadius: 17))
          .textSelection(.enabled)
      }
    }
  }
}

struct ReferencePane: View {
  let s: Studio
  let close: () -> Void
  var body: some View {
    VStack(spacing: 0) {
      HStack {
        Text("Reference").font(.headline)
        Spacer()
        Button("Close", systemImage: "xmark", action: close).labelStyle(.iconOnly)
          .frame(width: 36, height: 36).buttonStyle(.plain)
      }.padding(.horizontal, 16).padding(.vertical, 9)
      Divider()
      ScrollView {
        VStack(alignment: .leading, spacing: 16) {
          let target = s.primary?.node ?? s.board.page
          Label(target.name, systemImage: s.primary == nil ? "doc" : "square.3.layers.3d")
            .font(.subheadline.weight(.semibold))
          ArtworkPreview(s: s, selection: s.selection)
          Button("Show on canvas", systemImage: "scope") {
            close()
            s.openAgent(nil)
            s.fit(selected: s.primary != nil)
          }
          Divider()
          Button("Design guide", systemImage: "book") {
            close()
            s.sheet = .guide
          }
          Text(
            s.doc["design_md"].text.split(separator: "\n", omittingEmptySubsequences: false).map {
              String($0.drop(while: { $0 == "#" })).trimmingCharacters(in: .whitespaces)
            }.joined(separator: "\n")
          ).lineLimit(5).font(.subheadline).foregroundStyle(.secondary)
          Divider()
          Button("Rules and checks", systemImage: "checkmark.seal") {
            close()
            s.openPanel(.checks, asSheet: true)
          }
          ForEach(s.doc["rules"].array) { rule in
            Text(rule.ruleTitle).font(.subheadline)
          }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
      }
    }.background(Color(uiColor: .secondarySystemBackground))
  }
}

struct ArtworkPreview: View {
  let s: Studio
  let selection: [Int]
  var body: some View {
    let box = selection.isEmpty ? s.board.bounds : s.area
    let _ = s.mediaVersion
    Group {
      if let box,
        let image = try? ScenePainter().render(
          s, selection: selection, scale: 620 / max(1, box.width, box.height))
      {
        Image(uiImage: image).resizable().scaledToFit()
      } else {
        Image(systemName: "rectangle.dashed").font(.largeTitle).foregroundStyle(.secondary)
      }
    }.frame(maxWidth: .infinity).frame(minHeight: 85, maxHeight: 245)
      .padding(12).background(.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 16))
      .accessibilityLabel("Reference preview")
  }
}
