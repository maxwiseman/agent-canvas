import SwiftUI
import UniformTypeIdentifiers

private enum Scope: String, CaseIterable {
  case all = "All"
  case cloud = "Cloud"
  case local = "On device"
}

private enum BrowserSheet: Identifiable {
  case create, account
  case edit(BrowserProject, ProjectAction)
  var id: String {
    switch self {
    case .account: "account"
    case .create: "create"
    case .edit(let item, let action): item.id + action.rawValue
    }
  }
}

struct ProjectBrowser: View {
  @Environment(Library.self) private var library
  @State private var sheet: BrowserSheet?
  @State private var importing = false
  @State private var query = ""
  @State private var scope: Scope = .all
  @State private var deleting: BrowserProject?
  @State private var example: UIImage?
  @State private var openInCloud = false

  private var projects: [BrowserProject] {
    let local = library.deviceFiles.map(BrowserProject.local)
    let remote = library.projects.map(BrowserProject.cloud)
    let filter = query.trimmingCharacters(in: .whitespacesAndNewlines)
    return (local + remote).filter {
      (scope == .all || $0.cloud == (scope == .cloud))
        && (filter.isEmpty || $0.name.localizedCaseInsensitiveContains(filter))
    }.sorted {
      let a = $0.opened ?? .distantPast
      let b = $1.opened ?? .distantPast
      return a != b ? a > b : $0.modified > $1.modified
    }
  }

  var body: some View {
    GeometryReader { proxy in
      if #available(iOS 27.1, *), let fold = proxy.reservedRegions(kind: .division).first?.frame {
        if fold.height > fold.width {
          HStack(spacing: 0) {
            startPane.frame(width: max(0, fold.minX))
            Color.clear.frame(width: fold.width).accessibilityHidden(true)
            gallery(width: proxy.size.width - fold.maxX, divided: true)
          }
        } else {
          VStack(spacing: 0) {
            startPane.frame(height: max(0, fold.minY))
            Color.clear.frame(height: fold.height).accessibilityHidden(true)
            gallery(width: proxy.size.width, divided: true)
          }
        }
      } else {
        gallery(width: proxy.size.width, divided: false)
      }
    }
    .background(Color(uiColor: .systemGroupedBackground))
    .disabled(library.busy)
    .overlay { if library.busy && sheet == nil { BusyIndicator() } }
    .sheet(item: $sheet) { item in
      switch item {
      case .create: NewProjectFlow()
      case .account: BrowserAccount()
      case .edit(let project, let action): ProjectNameForm(project: project, action: action)
      }
    }
    .fileImporter(isPresented: $importing, allowedContentTypes: [.canvasProject, .json]) {
      selection in
      do { library.importFile(try selection.get(), cloud: openInCloud) } catch {
        library.failure = error.localizedDescription
      }
    }
    .alert(
      "Delete project?",
      isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
      presenting: deleting
    ) { item in
      Button("Delete", role: .destructive) { library.change(item, action: .delete, name: "") {} }
      Button("Cancel", role: .cancel) {}
    } message: { item in
      Text(
        item.cloud
          ? "Delete “\(item.name)” and its cloud history on every device? This cannot be undone."
          : "Delete “\(item.name)” from this device? This cannot be undone.")
    }
    .onChange(of: library.client?.login.email) { _, _ in
      scope = .all
    }
  }

  // Feature one project beside the actions when both panels have content.
  // A search or location filter always covers the complete library.
  private var featured: BrowserProject? {
    guard query.isEmpty, scope == .all, projects.count > 1,
      let first = projects.first, first.opened != nil
    else { return nil }
    return first
  }

  private var startPane: some View {
    NavigationStack {
      ScrollView {
        VStack(alignment: .leading, spacing: 22) {
          startActions
          if let item = featured {
            Text("Last opened").font(.title3.weight(.semibold))
            card(item)
          }
        }.frame(maxWidth: 420).padding(20)
      }
      .navigationTitle("Agent Canvas")
      .navigationBarTitleDisplayMode(.inline)
      .toolbar { ToolbarItem(placement: .topBarTrailing) { account } }
    }
  }

  private var account: some View {
    Button(
      library.client == nil ? "Sign in" : "Account",
      systemImage: library.client == nil ? "person.crop.circle" : "person.crop.circle.fill"
    ) { sheet = .account }
    .labelStyle(.iconOnly).accessibilityIdentifier("projects.account")
  }
  private func pickFile(cloud: Bool) {
    openInCloud = cloud
    importing = true
  }

  @ViewBuilder private func openFile(wide: Bool) -> some View {
    let label = Label("Open file", systemImage: "folder")
      .frame(maxWidth: wide ? .infinity : nil)
    if library.client == nil {
      Button {
        pickFile(cloud: false)
      } label: {
        label
      }
    } else {
      Menu {
        Button("Open on this device", systemImage: "folder") { pickFile(cloud: false) }
        Button("Import to cloud", systemImage: "icloud.and.arrow.up") { pickFile(cloud: true) }
      } label: {
        label
      }
    }
  }

  private var startActions: some View {
    VStack(spacing: 10) {
      Button {
        sheet = .create
      } label: {
        Label("New project", systemImage: "plus").frame(maxWidth: .infinity)
      }.buttonStyle(.glassProminent).controlSize(.large).accessibilityIdentifier("projects.new")
      openFile(wide: true).buttonStyle(.glass).controlSize(.large)
      if library.client == nil {
        Button("Sign in to sync", systemImage: "icloud") { sheet = .account }
          .padding(.top, 5)
      }
    }
  }

  private func gallery(width: CGFloat, divided: Bool) -> some View {
    let split = divided && featured != nil
    let entries = Array(projects.dropFirst(split ? 1 : 0))
    let recents =
      query.isEmpty && !split ? Array(entries.prefix(4).prefix { $0.opened != nil }) : []
    let rest = Array(entries.dropFirst(recents.count))
    let isEmpty = library.projects.isEmpty && library.deviceFiles.isEmpty
    return NavigationStack {
      ScrollView {
        VStack(alignment: .leading, spacing: 22) {
          if let error = library.failure, sheet == nil {
            HStack {
              Label(error, systemImage: "exclamationmark.triangle").font(.subheadline)
              Spacer()
              Button("Retry") {
                library.failure = nil
                library.refresh()
              }
            }.foregroundStyle(.secondary)
          }
          if !isEmpty && library.client != nil {
            Picker("Location", selection: $scope) {
              ForEach(Scope.allCases, id: \.self) { Text($0.rawValue) }
            }.pickerStyle(.segmented)
          }
          if isEmpty && library.refreshing {
            ProgressView("Loading projects…").frame(maxWidth: .infinity).padding(.top, 42)
          } else if isEmpty {
            VStack(spacing: 26) {
              exampleButton
              if !divided { startActions }
            }.frame(maxWidth: 420).frame(maxWidth: .infinity).padding(.top, 8)
          } else if entries.isEmpty {
            ContentUnavailableView(
              query.isEmpty ? "No projects here" : "No matching projects",
              systemImage: query.isEmpty ? "folder" : "magnifyingglass"
            )
            .frame(maxWidth: .infinity)
          } else {
            if !recents.isEmpty {
              VStack(alignment: .leading, spacing: 12) {
                Text("Recently opened").font(.title3.weight(.semibold))
                if recents.count == 1 {
                  card(recents[0]).frame(maxWidth: 420)
                } else {
                  ScrollView(.horizontal) {
                    LazyHStack(alignment: .top, spacing: 16) {
                      ForEach(recents) { item in
                        card(item).frame(width: min(320, max(202, width * 0.72)))
                      }
                    }.scrollTargetLayout()
                  }.scrollIndicators(.hidden).scrollTargetBehavior(.viewAligned)
                    .scrollClipDisabled()
                }
              }
            }
            if !rest.isEmpty {
              VStack(alignment: .leading, spacing: 12) {
                if !recents.isEmpty { Text("More projects").font(.title3.weight(.semibold)) }
                if entries.count == 1 && query.isEmpty {
                  card(rest[0]).frame(maxWidth: 420)
                } else {
                  LazyVGrid(
                    columns: [
                      GridItem(
                        .adaptive(minimum: width < 540 ? 147 : 201, maximum: 330), spacing: 14,
                        alignment: .topLeading)
                    ], alignment: .leading, spacing: 19
                  ) {
                    ForEach(rest) { item in card(item) }
                  }
                }
              }
            }
          }
        }.frame(maxWidth: .infinity, alignment: .leading)
          .scenePadding(.horizontal).padding(.top, 12).padding(.bottom, 34)
      }
      .refreshable {
        library.failure = nil
        library.refresh()
      }
      .navigationTitle("Projects")
      .toolbar {
        if !divided {
          ToolbarItem(placement: .topBarLeading) { account }
          if !isEmpty {
            ToolbarItemGroup(placement: .topBarTrailing) {
              openFile(wide: false).labelStyle(.iconOnly)
              Button("New project", systemImage: "plus") { sheet = .create }
                .accessibilityIdentifier("projects.new")
            }
          }
        }
      }
      .modifier(ProjectSearch(active: !isEmpty, query: $query))
    }
  }

  private var exampleButton: some View {
    Button {
      library.create(sample: true, cloud: false)
    } label: {
      VStack(alignment: .leading, spacing: 10) {
        ProjectArtwork(image: example)
        HStack {
          VStack(alignment: .leading, spacing: 3) {
            Text("Forma Festival").font(.headline)
            Text("Open an editable example").font(.subheadline).foregroundStyle(.secondary)
          }
          Spacer()
          Image(systemName: "arrow.up.right").foregroundStyle(.secondary)
        }.padding(.horizontal, 3)
      }
    }.buttonStyle(.plain).accessibilityLabel("Open Forma example")
      .task {
        if example == nil, let doc = try? Engine.new(sample: true) {
          example = try? await BrowserProject.image(doc)
        }
      }
  }

  private func card(_ item: BrowserProject) -> some View {
    BrowserCard(project: item) { action in
      if action == .delete { deleting = item } else { sheet = .edit(item, action) }
    }
  }
}

private struct ProjectSearch: ViewModifier {
  let active: Bool
  @Binding var query: String
  @ViewBuilder func body(content: Content) -> some View {
    if active {
      content.searchable(text: $query, prompt: "Search projects").autocorrectionDisabled()
    } else {
      content
    }
  }
}

private struct ProjectArtwork: View {
  let image: UIImage?
  var body: some View {
    RoundedRectangle(cornerRadius: 16, style: .continuous).fill(.quaternary.opacity(0.75))
      .aspectRatio(1.61, contentMode: .fit)
      .overlay {
        if let image {
          Image(uiImage: image).resizable().scaledToFit().padding(14)
        } else {
          Image(systemName: "doc").font(.title).foregroundStyle(.tertiary)
        }
      }.accessibilityHidden(true)
  }
}

private struct BrowserCard: View {
  let project: BrowserProject
  let mutate: (ProjectAction) -> Void
  @Environment(Library.self) private var library
  @State private var image: UIImage?
  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      Button {
        switch project {
        case .cloud(let p): library.choose(p)
        case .local(let f): library.choose(f)
        }
      } label: {
        VStack(alignment: .leading, spacing: 8) {
          ProjectArtwork(image: image)
          VStack(alignment: .leading, spacing: 3) {
            Text(project.name).font(.subheadline.weight(.semibold)).lineLimit(1)
            HStack(spacing: 4) {
              Image(
                systemName: project.cloud
                  ? "icloud" : (UIDevice.current.userInterfaceIdiom == .pad ? "ipad" : "iphone"))
              let date = project.opened ?? project.modified
              if date != .distantPast {
                Text(date, format: .relative(presentation: .numeric, unitsStyle: .abbreviated))
                  .lineLimit(1)
              }
            }.font(.caption).foregroundStyle(.secondary)
          }.frame(maxWidth: .infinity, minHeight: 40, alignment: .leading).padding(.trailing, 38)
            .padding(.leading, 2)
        }.contentShape(.rect)
      }.buttonStyle(.plain)
        .accessibilityLabel("Open \(project.name)")
        .accessibilityHint(project.cloud ? "Cloud project" : "On this device")
        .contextMenu { actions }
    }
    .overlay(alignment: .bottomTrailing) {
      Menu {
        actions
      } label: {
        Image(systemName: "ellipsis").frame(width: 40, height: 40).contentShape(.rect)
      }.tint(.secondary).accessibilityLabel("Actions for \(project.name)")
    }
    .task(id: project.previewKey) {
      let result = try? await project.preview(using: library.client)
      if !Task.isCancelled { image = result }
    }
  }
  @ViewBuilder private var actions: some View {
    Button("Rename", systemImage: "pencil") { mutate(.rename) }
    Button("Duplicate", systemImage: "square.on.square") { mutate(.duplicate) }
    Divider()
    Button("Delete", systemImage: "trash", role: .destructive) { mutate(.delete) }
  }
}

struct BusyIndicator: View {
  var body: some View {
    ProgressView().controlSize(.large).padding(20)
      .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20))
  }
}
