import SwiftUI

extension Studio {
  func insertPhoto(_ data: Data) async throws {
    let image = try await media.add(data, client: room?.client)
    let center =
      area?.centerPoint
      ?? camera.world(CGPoint(x: camera.size.width / 2, y: camera.size.height / 2))
    let scale = min(1, 500 / max(1, image.size.width, image.size.height))
    let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
    let frame = CGRect(
      x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width,
      height: size.height)
    if edit([
      "op": "draw", "kind": ["type": "image", "data_uri": image.ref], "bounds": frame.fields,
      "name": "Photo",
    ]) != nil {
      tool = .move
      fit(selected: true)
    }
  }
}

struct StudioHeader: View {
  @Bindable var s: Studio
  let wide: Bool
  let allowLeft: Bool
  @Binding var picking: Bool
  @Environment(Library.self) private var library

  var body: some View {
    Group {
      if wide {
        HStack(spacing: 12) {
          tabs
          projects.frame(maxWidth: 230)
          HStack(spacing: 0) {
            if s.chat == nil || s.floating {
              history
              Divider().frame(height: 19).padding(.horizontal, 5)
              if allowLeft {
                control("Layers sidebar", "sidebar.left", selected: s.leftVisible) {
                  s.leftVisible.toggle()
                }
              }
              control("Design sidebar", "sidebar.right", selected: s.rightVisible) {
                s.rightVisible.toggle()
              }
            }
            control("Export", "square.and.arrow.up") { s.sheet = .export }
            more
          }.frame(maxWidth: .infinity, alignment: .trailing)
        }
        .padding(.horizontal, 14).padding(.vertical, 5)
      } else {
        HStack(spacing: 8) {
          projects.glassEffect(.regular.interactive())
          Spacer(minLength: 0)
          HStack(spacing: 0) {
            Button {
              if let agent = s.lastAgent {
                s.openAgent(agent.id)
              } else {
                s.addAgent(trainer: false)
              }
            } label: {
              Group {
                if let agent = s.lastAgent {
                  AgentPortrait(seed: agent["avatar"].int, side: 29, state: s.mood(agent))
                } else {
                  Image(systemName: "sparkle")
                }
              }.frame(width: 44, height: 44).contentShape(Circle())
            }
            .accessibilityLabel(s.lastAgent?.name ?? "New agent")
            .accessibilityIdentifier("header.chat")
            .contextMenu { agentMenu }
            more
          }.glassEffect()
        }.padding(.horizontal, 12)
      }
    }
    .buttonStyle(.plain).foregroundStyle(.primary)
  }

  private func control(
    _ title: String, _ icon: String, selected: Bool = false, action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      Image(systemName: icon).font(.body.weight(.medium))
        .foregroundStyle(selected ? Color.accentColor : Color.primary)
        .frame(width: wide ? 38 : 44, height: wide ? 38 : 44).contentShape(Rectangle())
    }.help(title).accessibilityLabel(title)
  }

  private var projects: some View {
    Menu {
      Button("Projects", systemImage: "folder") { s.sheet = .project }
      Button("Rename", systemImage: "pencil") { s.sheet = .rename }
      if let room = s.room {
        Button(room.status, systemImage: "icloud") { s.sheet = .sync }
        Button("Version history", systemImage: "clock.arrow.circlepath") { s.sheet = .history }
      } else {
        Button("Save to cloud", systemImage: "icloud.and.arrow.up") {
          if library.client != nil { library.uploadCopy() } else { s.sheet = .account }
        }
      }
      Button("Export", systemImage: "square.and.arrow.up") { s.sheet = .export }
      Divider()
      ForEach(s.doc.pages) { page in
        Button(page.name, systemImage: page.id == s.pageID ? "checkmark" : "doc") { s.go(page.id) }
      }
    } label: {
      HStack(spacing: 7) {
        if let room = s.room {
          Image(
            systemName: room.issue != nil || room.conflict
              ? "exclamationmark.icloud" : (room.dirty ? "icloud.and.arrow.up" : "icloud")
          )
          .foregroundStyle(room.issue != nil || room.conflict ? Color.orange : Color.secondary)
        }
        Text(s.doc.name).font(.headline).lineLimit(1)
        Image(systemName: "chevron.down").font(.caption.weight(.semibold)).foregroundStyle(
          .secondary)
      }
      .frame(height: 44).padding(.horizontal, 14).contentShape(.capsule)
    }
    .accessibilityIdentifier("header.projects")
    .accessibilityValue(s.room?.status ?? "On device")
  }

  @ViewBuilder private var agentMenu: some View {
    Button("New designer", systemImage: "paintbrush") { s.addAgent(trainer: false) }
    Button("New trainer", systemImage: "graduationcap") { s.addAgent(trainer: true) }
    ForEach(s.doc.agents) { agent in
      Button(agent.name, systemImage: agent.trainer ? "graduationcap" : "paintbrush") {
        s.openAgent(agent.id)
      }
    }
  }
  private var tabs: some View {
    HStack(spacing: 4) {
      let onCanvas = s.chat == nil || s.floating
      control("Canvas", "square.grid.2x2") { s.openAgent(nil) }
        .background(.primary.opacity(onCanvas ? 0.09 : 0), in: RoundedRectangle(cornerRadius: 11))
      if !s.tabs.isEmpty {
        ScrollView(.horizontal) {
          HStack(spacing: 4) {
            ForEach(s.tabs, id: \.self) { id in
              if let agent = s.doc.agents.first(where: { $0.id == id }) {
                let active = s.chat == id && !s.floating
                HStack(spacing: 2) {
                  Button {
                    s.openAgent(id)
                  } label: {
                    HStack(spacing: 6) {
                      AgentPortrait(seed: agent["avatar"].int, side: 24, state: s.mood(agent))
                      Text(agent.name).lineLimit(1).font(.subheadline.weight(.medium)).frame(
                        width: 70, alignment: .leading)
                    }.padding(.leading, 4).frame(height: 30).contentShape(Rectangle())
                  }
                  Button {
                    s.closeTab(id)
                  } label: {
                    Image(systemName: "xmark").font(.caption.bold()).foregroundStyle(.secondary)
                      .frame(width: 30, height: 30).contentShape(.rect)
                  }
                  .buttonStyle(.borderless)
                  .accessibilityLabel("Close \(agent.name)")
                }.padding(4)
                  .background(
                    .primary.opacity(active ? 0.09 : 0), in: RoundedRectangle(cornerRadius: 11))
              }
            }
          }
        }.scrollIndicators(.hidden).frame(
          maxWidth: CGFloat(s.tabs.count * 148 - 4), maxHeight: 40, alignment: .leading
        ).clipped()
      }
      Menu {
        agentMenu
      } label: {
        Image(systemName: "plus").frame(width: 36, height: 38).contentShape(.rect)
      }
      .accessibilityLabel("Add agent")
    }.frame(maxWidth: .infinity, alignment: .leading)
  }
  @ViewBuilder private var history: some View {
    control("Undo", "arrow.uturn.backward") { s.history() }.disabled(!s.canUndo)
    control("Redo", "arrow.uturn.forward") { s.history(redo: true) }.disabled(!s.canRedo)
  }
  private var more: some View {
    Menu {
      if !wide {
        ControlGroup {
          Button("Undo", systemImage: "arrow.uturn.backward") { s.history() }.disabled(!s.canUndo)
          Button("Redo", systemImage: "arrow.uturn.forward") { s.history(redo: true) }.disabled(
            !s.canRedo)
          Button("Export", systemImage: "square.and.arrow.up") { s.sheet = .export }
        }
      }
      Menu("Agents", systemImage: "sparkles") { agentMenu }
      Button("Add product", systemImage: "plus.rectangle") { s.sheet = .products }
      Button("Insert photo", systemImage: "photo") { picking = true }
      Button("Design guide", systemImage: "book") { s.sheet = .guide }
      Button("Check design", systemImage: "checkmark.seal") { s.openPanel(.checks, asSheet: true) }
      Divider()
      Button("Fit page", systemImage: "arrow.down.right.and.arrow.up.left") { s.fit() }
      Button("Fit selection", systemImage: "scope") { s.fit(selected: true) }.disabled(
        s.selection.isEmpty)
      Toggle("Select multiple", systemImage: "checkmark.circle", isOn: $s.multi)
      Toggle("Dot grid", systemImage: "square.grid.3x3.fill", isOn: $s.showGrid)
      Toggle("Show comments", systemImage: "bubble.left", isOn: $s.showPins)
      Toggle("Flat apparel", systemImage: "tshirt", isOn: $s.flat)
    } label: {
      Image(systemName: "ellipsis").font(.body.weight(.semibold))
        .frame(width: wide ? 38 : 44, height: wide ? 38 : 44).contentShape(.rect)
    }.accessibilityLabel("Canvas options")
  }
}
struct ToolShelf: View {
  @Bindable var s: Studio
  @Binding var picking: Bool
  let layout: DockLayout
  private var side: CGFloat { layout.button }
  var body: some View {
    HStack(spacing: layout.spacing) {
      button(.move)
        .contextMenu { Toggle("Select multiple", isOn: $s.multi) }
      Menu {
        Button("Draw frame", systemImage: Tool.frame.symbol) { choose(.frame) }
        Button("Add product", systemImage: "plus.rectangle.on.rectangle") { s.sheet = .products }
      } label: {
        icon(.frame)
      } primaryAction: {
        choose(.frame)
      }
      .accessibilityLabel("Frame").accessibilityHint("Touch and hold for product presets")
      group(Tool.shapes, "Shapes")
      group([.pencil, .pen], "Drawing")
      button(.text)
      if layout.photo {
        Button {
          picking = true
        } label: {
          Image(systemName: "photo").frame(width: side, height: side).contentShape(Circle())
        }.accessibilityLabel("Insert photo")
      }
      button(.hand)
      button(.comment)
    }
    .font(.system(size: side * 0.44, weight: .medium))
    .buttonStyle(.plain).foregroundStyle(.primary)
    .padding(5)
    .glassEffect(.regular, in: .capsule)
    .accessibilityElement(children: .contain).accessibilityIdentifier("canvas.tools")
  }
  private func choose(_ tool: Tool) {
    s.activity()
    s.tool = tool
    if tool == .comment { s.showPins = true }
  }
  private func icon(_ tool: Tool, choices: Bool = false) -> some View {
    let active = s.tool == tool
    return Image(systemName: tool.symbol)
      .symbolVariant(active && tool == .move ? .fill : .none)
      .overlay(alignment: .bottomTrailing) {
        if choices {
          Image(systemName: "chevron.down").font(.system(size: 7, weight: .bold)).offset(x: 7, y: 3)
        }
      }
      .foregroundStyle(active ? Color.white : Color.primary)
      .frame(width: side, height: side)
      .background(active ? Color.blue : Color.clear, in: Circle())
      .contentShape(Circle())
      .accessibilityAddTraits(active ? [.isSelected] : [])
  }
  private func button(_ tool: Tool) -> some View {
    Button {
      choose(tool)
    } label: {
      icon(tool)
    }
    .help(tool.title).accessibilityLabel(tool.title).accessibilityIdentifier(
      "tool." + tool.rawValue)
  }
  private func group(_ options: [Tool], _ name: String) -> some View {
    let current = options.contains(s.tool) ? s.tool : options[0]
    return Menu {
      ForEach(options) { tool in
        Button(tool.title, systemImage: tool.symbol) { choose(tool) }
      }
    } label: {
      icon(current, choices: true)
    }
    .accessibilityLabel(name)
  }
}
