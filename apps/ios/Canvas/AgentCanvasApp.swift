import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

@main
struct AgentCanvasApp: App {
  var body: some Scene {
    WindowGroup { Workspace() }
      .commands {
        CommandGroup(replacing: .undoRedo) {
          Button("Undo") { focused?.history() }.keyboardShortcut("z").disabled(
            focused?.canUndo != true)
          Button("Redo") { focused?.history(redo: true) }.keyboardShortcut(
            "z", modifiers: [.command, .shift]
          ).disabled(focused?.canRedo != true)
        }
        CommandMenu("Canvas") {
          Button("Fit page") { focused?.fit() }.keyboardShortcut("1", modifiers: .shift)
          Button("Fit selection") { focused?.fit(selected: true) }.keyboardShortcut(
            "2", modifiers: .shift)
          Button("New agent") { _ = focused?.addAgent(trainer: false) }.keyboardShortcut("t")
          Button("Export") { focused?.sheet = .export }.keyboardShortcut(
            "e", modifiers: [.command, .shift])
        }
      }
  }
  @FocusedValue(Studio.self) private var focused
}

private struct Workspace: View {
  @State private var library = Library()
  @Environment(\.scenePhase) private var phase
  var body: some View {
    Group {
      if let studio = library.studio {
        EditorWorkspace(s: studio)
          .id(ObjectIdentifier(studio))
          .focusedSceneValue(studio)
      } else if let failure = library.failure {
        ContentUnavailableView {
          Label("Project unavailable", systemImage: "doc.badge.exclamationmark")
        } description: {
          Text(failure)
        } actions: {
          Button("Open a new project") { library.create() }
        }
      } else {
        ProgressView("Opening canvas…")
      }
    }
    .environment(library)
    .onAppear { library.start() }
    .onChange(of: phase) { _, next in library.scene(active: next == .active) }
    .onOpenURL { library.importFile($0) }
  }
}

extension Studio {
  func reference(_ id: Int) {
    guard let item = board.items[id] else { return }
    let conversation = chat
    go(item.page, selecting: id == item.page ? nil : id)
    chat = conversation
  }
}

/// Compact screens use sheets. Unfolded devices can keep the design next to
/// the inspector or conversation without placing controls across a division.
struct EditorWorkspace: View {
  @Bindable var s: Studio
  @Environment(Library.self) private var library
  @Environment(\.horizontalSizeClass) private var sizeClass
  @State private var photo: PhotosPickerItem?
  @State private var picking = false
  @State private var preparing = false

  var showingError: Binding<Bool> {
    Binding(
      get: { s.sheet == nil && (s.error != nil || library.failure != nil) },
      set: {
        if !$0 {
          s.error = nil
          library.failure = nil
        }
      })
  }

  var body: some View {
    GeometryReader { area in
      if #available(iOS 27.1, *), let region = area.reservedRegions(kind: .division).first {
        divided(area.size, by: region.frame)
      } else if area.size.width >= 710 && area.size.height >= 530 && sizeClass != .compact {
        expanded(width: area.size.width)
      } else {
        compact
      }
    }
    .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
    .sheet(item: $s.sheet) { kind in StudioSheet(s: s, kind: kind) }
    .photosPicker(isPresented: $picking, selection: $photo, matching: .images)
    .onChange(of: photo) { _, next in
      guard let next else { return }
      preparing = true
      Task {
        defer {
          preparing = false
          photo = nil
        }
        do {
          guard let data = try await next.loadTransferable(type: Data.self) else {
            throw CanvasIssue("Could not read this photograph.")
          }
          try await s.insertPhoto(data)
        } catch { s.issue(error) }
      }
    }
    .overlay(alignment: .top) {
      if preparing || library.busy && s.sheet == nil {
        ProgressView().padding(12).glassEffect().padding(.top, 64)
      } else if let message = s.message {
        Text(message).font(.subheadline).padding(.vertical, 10).padding(.horizontal, 15)
          .glassEffect().padding(.horizontal, 12).padding(.top, 66).allowsHitTesting(false)
      }
    }
    .alert("Agent Canvas", isPresented: showingError) {
      Button("OK", role: .cancel) {}
    } message: {
      Text(s.error ?? library.failure ?? "")
    }
  }

  @ViewBuilder var compact: some View {
    if let agent = s.currentAgent, !s.floating {
      Conversation(s: s, agent: agent, mode: .full)
    } else {
      CanvasPane(s: s, style: .phone, picking: $picking)
    }
  }

  func expanded(width: CGFloat) -> some View {
    let useLeft = width >= 1030 && s.leftVisible
    let useRight = s.rightVisible
    return VStack(spacing: 0) {
      StudioHeader(s: s, wide: true, allowLeft: width >= 1030, picking: $picking)
      Divider()
      if let agent = s.currentAgent, !s.floating {
        Conversation(s: s, agent: agent, mode: .tab)
      } else {
        HStack(spacing: 0) {
          if useLeft {
            Panel(s: s, side: .leading)
              .frame(width: min(266, width * 0.21))
            Divider()
          }
          CanvasPane(s: s, style: .pad(hasLayers: useLeft, hasDesign: useRight), picking: $picking)
          if useRight {
            Divider()
            Panel(s: s, side: .trailing)
              .frame(width: min(304, max(250, width * 0.235)))
          }
        }
      }
    }
  }

  @ViewBuilder private func divided(_ size: CGSize, by fold: CGRect) -> some View {
    if fold.height > fold.width {
      HStack(spacing: 0) {
        CanvasPane(s: s, style: .duo, picking: $picking).frame(width: max(0, fold.minX))
        Color.clear.frame(width: fold.width).accessibilityHidden(true)
        secondary.frame(width: max(0, size.width - fold.maxX))
      }
    } else {
      VStack(spacing: 0) {
        CanvasPane(s: s, style: .duo, picking: $picking).frame(height: max(0, fold.minY))
        Color.clear.frame(height: fold.height).accessibilityHidden(true)
        secondary.frame(height: max(0, size.height - fold.maxY))
      }
    }
  }

  @ViewBuilder var secondary: some View {
    if let a = s.currentAgent, !s.floating {
      Conversation(s: s, agent: a, mode: .pane)
    } else {
      Panel(s: s, side: .all)
    }
  }
}

enum CanvasStyle {
  case phone
  case pad(hasLayers: Bool, hasDesign: Bool)
  case duo
  var header: Bool {
    if case .pad = self { return false }
    return true
  }
  var panels: [Inspector] {
    switch self {
    case .phone: [.layers, .design]
    case .pad(let left, let right):
      (left ? [] : [Inspector.layers]) + (right ? [] : [Inspector.design])
    case .duo: []
    }
  }
}

/// Compute the glass capsules and the camera reservation together. Wide
/// panes put all groups on the same centerline. Stacked groups share edges.
struct DockLayout {
  static let edge: CGFloat = 12
  static let gap: CGFloat = 10
  let inline: Bool
  let photo: Bool
  let button: CGFloat
  let spacing: CGFloat
  let stripWidth: CGFloat
  let zoomWidth: CGFloat
  let rowHeight: CGFloat
  let panelWidth: CGFloat
  let reserved: CGFloat

  init(width: CGFloat, panels: Int, floating: Bool = false) {
    let available = max(0, width - 2 * Self.edge)
    let left: CGFloat = panels == 0 ? 0 : CGFloat(panels) * 44 + 10
    let right: CGFloat = panels == 2 ? 98 : 76
    let gaps = Self.gap * CGFloat(panels > 0 ? 2 : 1)
    let remaining = available - left - right - gaps
    inline = remaining >= 290
    let room = inline ? remaining : available
    photo = room >= 362
    let count: CGFloat = photo ? 8 : 7
    button = min(44, max(26, ((room - 10) / count).rounded(.down)))
    spacing = max(0, min(8, (room - 10 - button * count) / (count - 1)))
    stripWidth = button * count + spacing * (count - 1) + 10
    zoomWidth = inline ? right : (panels == 2 ? 88 : 72)
    rowHeight = inline ? button + 10 : 44
    panelWidth = inline ? left : CGFloat(panels) * 44
    reserved = Self.edge + button + 10 + (inline || floating ? 0 : Self.gap + rowHeight)
  }
}

struct CanvasPane: View {
  @Bindable var s: Studio
  let style: CanvasStyle
  @Binding var picking: Bool

  var body: some View {
    GeometryReader { area in
      let layout = DockLayout(
        width: area.size.width, panels: style.panels.count, floating: s.floating)
      let headerGap: CGFloat = area.safeAreaInsets.top > 0 ? 4 : 12
      let chrome = CanvasChrome(upper: style.header ? 44 + headerGap : 0, lower: layout.reserved)
      ZStack {
        CanvasSurface(studio: s, chrome: chrome)
          .ignoresSafeArea(.container, edges: style.header ? [.top, .bottom] : [.bottom])
        VStack(spacing: 0) {
          if style.header {
            StudioHeader(s: s, wide: false, allowLeft: false, picking: $picking).padding(
              .top, headerGap)
          }
          Spacer(minLength: 0)
          if let agent = s.currentAgent, s.floating {
            HStack {
              Spacer(minLength: 0)
              Conversation(s: s, agent: agent, mode: .pip)
                .frame(
                  width: max(0, min(365, area.size.width - 24)),
                  height: min(456, max(130, area.size.height - chrome.upper - chrome.lower - 16))
                )
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 24))
                .clipShape(RoundedRectangle(cornerRadius: 24))
                .overlay(RoundedRectangle(cornerRadius: 24).stroke(.quaternary))
                .shadow(color: .black.opacity(0.12), radius: 18, y: 5)
            }.padding(.horizontal, 12).padding(.vertical, 8)
          }
          dock(layout)
        }.padding(.bottom, DockLayout.edge)
      }
    }
  }

  @ViewBuilder private func dock(_ layout: DockLayout) -> some View {
    if layout.inline {
      HStack(alignment: .center, spacing: DockLayout.gap) {
        panelButtons(layout)
        ToolShelf(s: s, picking: $picking, layout: layout)
        zoom(layout)
      }
    } else {
      VStack(spacing: DockLayout.gap) {
        if !s.floating {
          HStack(spacing: 0) {
            panelButtons(layout)
            Spacer(minLength: 0)
            zoom(layout)
          }
          .frame(width: layout.stripWidth)
        }
        ToolShelf(s: s, picking: $picking, layout: layout)
      }
    }
  }

  @ViewBuilder private func panelButtons(_ layout: DockLayout) -> some View {
    if !style.panels.isEmpty {
      HStack(spacing: 0) {
        ForEach(style.panels) { option in
          Button {
            s.openPanel(option, asSheet: true)
          } label: {
            Image(systemName: option.icon).font(.system(size: 18, weight: .medium))
              .frame(width: 44, height: layout.rowHeight).contentShape(.rect)
          }
          .accessibilityLabel(option.title)
          .accessibilityIdentifier("canvas." + option.rawValue)
        }
      }.frame(width: layout.panelWidth, height: layout.rowHeight)
        .buttonStyle(.plain).glassEffect(.regular, in: .capsule)
    }
  }

  private func zoom(_ layout: DockLayout) -> some View {
    Menu {
      Button("Fit page", systemImage: "arrow.down.right.and.arrow.up.left") { s.fit() }
      Button("Fit selection", systemImage: "scope") { s.fit(selected: true) }.disabled(
        s.selection.isEmpty)
      ForEach([0.25, 0.5, 1, 2, 4], id: \.self) { value in
        Button("\(Int(value*100))%") { s.magnify(value) }
      }
    } label: {
      HStack(spacing: 5) {
        Text("\(Int((s.zoom*100).rounded()))%").monospacedDigit().font(
          .subheadline.weight(.semibold)
        )
        .lineLimit(1).minimumScaleFactor(0.72)
        Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold))
          .foregroundStyle(.secondary)
      }.padding(.horizontal, 8)
        .frame(width: layout.zoomWidth, height: layout.rowHeight).contentShape(.capsule)
    }
    .buttonStyle(.plain).foregroundStyle(.primary).glassEffect(.regular.interactive(), in: .capsule)
    .accessibilityLabel("Zoom").accessibilityValue("\(Int((s.zoom*100).rounded())) percent")
    .accessibilityIdentifier("canvas.zoom")
  }
}
