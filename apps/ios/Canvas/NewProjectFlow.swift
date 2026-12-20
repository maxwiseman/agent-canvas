import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

struct NewProjectFlow: View {
  private enum Method: Hashable { case blank, brand }
  @Environment(Library.self) private var library
  @Environment(\.dismiss) private var dismiss
  @State private var name = ""
  @State private var brief = ""
  @State private var assets = [BrandAsset]()
  @State private var photos = [PhotosPickerItem]()
  @State private var choosingFiles = false
  @State private var signingIn = false
  @State private var reading = false
  @State private var cloud = true
  private var hosted: Bool { cloud && library.client != nil }
  var body: some View {
    NavigationStack {
      List {
        NavigationLink(value: Method.blank) {
          choice(
            "Start from scratch", "An empty canvas with your own pages and agents.", "square.dashed"
          )
        }
        NavigationLink(value: Method.brand) {
          choice(
            "Import a brand", "Bring logos, images, and PDFs together in a design guide.",
            "square.and.arrow.down")
        }
        Section {
          Button("Open Forma example", systemImage: "square.on.square") {
            library.create(sample: true, cloud: false)
          }
        }
      }
      .navigationTitle("New project")
      .navigationBarTitleDisplayMode(.inline)
      .toolbar {
        ToolbarItem(placement: .cancellationAction) {
          Button("Cancel", systemImage: "xmark") { dismiss() }
        }
      }
      .navigationDestination(for: Method.self) { method in
        setup(method)
      }
    }
    .modifier(ProjectOperation())
    .sheet(isPresented: $signingIn) { BrowserAccount() }
    .interactiveDismissDisabled(library.busy || reading)
    .fileImporter(
      isPresented: $choosingFiles, allowedContentTypes: [.image, .pdf],
      allowsMultipleSelection: true
    ) { result in
      do {
        let urls = try result.get()
        prepare {
          guard urls.count <= 8 - assets.count else {
            throw CanvasIssue("Choose up to eight assets.")
          }
          var files = [BrandAsset]()
          for url in urls {
            let asset = try await Task.detached(priority: .userInitiated) {
              try BrandAsset(url: url)
            }.value
            files.append(asset)
            try BrandAsset.validate(assets + files)
          }
          return files
        }
      } catch { library.failure = error.localizedDescription }
    }
    .onChange(of: photos) { _, next in
      if next.isEmpty { return }
      prepare {
        defer { photos = [] }
        var batch = [BrandAsset]()
        for item in next {
          guard let data = try await item.loadTransferable(type: Data.self) else {
            throw CanvasIssue("Could not read a photograph.")
          }
          let title = "Photo \(assets.count + batch.count + 1)"
          let photo = try await Task.detached(priority: .userInitiated) {
            try BrandAsset(data: data, filename: title)
          }.value
          batch.append(photo)
          try BrandAsset.validate(assets + batch)
        }
        return batch
      }
    }
  }
  private func prepare(_ operation: @escaping @MainActor () async throws -> [BrandAsset]) {
    guard !reading else { return }
    reading = true
    Task {
      defer { reading = false }
      do { assets += try await operation() } catch { library.failure = error.localizedDescription }
    }
  }
  private func choice(_ text: String, _ description: String, _ icon: String) -> some View {
    HStack(spacing: 16) {
      Image(systemName: icon).font(.title2).foregroundStyle(.tint).frame(width: 28)
      VStack(alignment: .leading, spacing: 5) {
        Text(text).font(.headline)
        Text(description).font(.subheadline).foregroundStyle(.secondary).fixedSize(
          horizontal: false, vertical: true)
      }
    }.padding(.vertical, 10)
  }

  private func setup(_ method: Method) -> some View {
    let brand = method == .brand
    let valid =
      BrowserName.valid(name) && (!brand || (!assets.isEmpty && brief.unicodeScalars.count <= 6000))
    return Form {
      Section {
        TextField("Project name", text: $name).autocorrectionDisabled().submitLabel(.done)
        if library.client != nil {
          Picker("Save to", selection: $cloud) {
            Text("Cloud").tag(true)
            Text("On this device").tag(false)
          }
        }
      }
      if brand {
        references
        Section("Brand brief") {
          TextField("Audience, tone, or guidelines to preserve…", text: $brief, axis: .vertical)
            .lineLimit(3...8)
        }
      }
      Section {
        Button {
          library.create(
            name: name, cloud: hosted, assets: brand ? assets : [], brief: brand ? brief : "")
        } label: {
          Text(brand ? (hosted ? "Generate guide" : "Save on device") : "Create project")
            .font(.headline).frame(maxWidth: .infinity)
        }.buttonStyle(.glassProminent).controlSize(.large).disabled(!valid || reading)
        if library.client == nil {
          Button("Sign in to sync", systemImage: "icloud") { signingIn = true }
            .frame(maxWidth: .infinity).padding(.top, 6)
        }
      } footer: {
        if brand {
          Text(
            hosted
              ? "Pip will send these files, including all PDF pages, to the cloud model to draft an editable guide and extract brand colors."
              : "Files stay on this device. Save the project to the cloud to generate a guide with Pip."
          )
        } else if !hosted {
          Text("Stored on this device. You can save a cloud copy later.")
        }
      }.listRowBackground(Color.clear).listRowInsets(EdgeInsets())
    }
    .scrollDismissesKeyboard(.interactively)
    .navigationTitle(brand ? "Import a brand" : "Start from scratch")
    .navigationBarTitleDisplayMode(.inline)
    .navigationBarBackButtonHidden(library.busy || reading)
    .toolbar { if library.busy { ToolbarItem(placement: .confirmationAction) { ProgressView() } } }
  }

  private var references: some View {
    Section {
      ForEach($assets) { $asset in
        HStack(spacing: 12) {
          Image(uiImage: asset.thumbnail).resizable().scaledToFit().padding(4).frame(
            width: 48, height: 48
          )
          .background(.quaternary, in: RoundedRectangle(cornerRadius: 8))
          VStack(alignment: .leading, spacing: 4) {
            Text(asset.name).font(.subheadline.weight(.medium)).lineLimit(1)
            if asset.pdf != nil {
              Text("PDF · \(asset.pages) \(asset.pages==1 ? "page" : "pages")").font(.caption)
                .foregroundStyle(.secondary)
            } else {
              Button(
                asset.logo ? "Logo" : "Reference",
                systemImage: asset.logo ? "checkmark.circle.fill" : "circle"
              ) {
                asset.logo.toggle()
              }.font(.caption).buttonStyle(.borderless).accessibilityLabel(
                "Use \(asset.name) as a logo"
              ).accessibilityValue(asset.logo ? "Yes" : "No")
            }
          }
          Spacer()
          Button("Remove \(asset.name)", systemImage: "xmark.circle.fill") {
            let id = asset.id
            assets.removeAll { $0.id == id }
          }.labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(.secondary)
        }
      }
      if reading { ProgressView("Preparing files…") }
      if assets.count < 8 && !reading {
        Button("Choose files", systemImage: "folder") { choosingFiles = true }
        PhotosPicker(selection: $photos, maxSelectionCount: 8 - assets.count, matching: .images) {
          Label("Choose photos", systemImage: "photo.on.rectangle")
        }
      }
    } header: {
      HStack {
        Text("Brand assets")
        Spacer()
        Text("\(assets.count) of 8")
      }
    } footer: {
      Text(
        assets.isEmpty
          ? "Choose images or PDFs. PDFs can total up to 20 MB."
          : "Mark logo images to reuse them as variants on the canvas.")
    }
  }
}
