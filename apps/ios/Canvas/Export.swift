import SwiftUI
import UniformTypeIdentifiers

extension UTType {
  static let canvasProject = UTType(exportedAs: "dev.agentcanvas.project", conformingTo: .json)
}

private struct ExportedFile: FileDocument {
  static var readableContentTypes: [UTType] { [.canvasProject, .png, .svg, .pdf] }
  let data: Data
  init(_ data: Data) { self.data = data }
  init(configuration: ReadConfiguration) throws {
    guard let bytes = configuration.file.regularFileContents else {
      throw CanvasIssue("Expected a file.")
    }
    data = bytes
  }
  func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
    FileWrapper(regularFileWithContents: data)
  }
}

struct ExportForm: View {
  let s: Studio
  @State private var type = UTType.png
  @State private var exporting = false
  @State private var busy = false
  @State private var file: ExportedFile?
  @State private var selected = true
  @State private var flat = false
  @State private var scale = 1.0
  private var ids: [Int] { selected ? s.selection : [] }
  private var title: String {
    type == .canvasProject
      ? s.doc.name : (ids.count == 1 ? s.primary?.name ?? s.board.page.name : s.board.page.name)
  }

  var body: some View {
    Form {
      Section {
        Picker("Format", selection: $type) {
          Text("PNG").tag(UTType.png)
          Text("SVG").tag(UTType.svg)
          Text("PDF").tag(UTType.pdf)
          Text("Project (.canvas)").tag(UTType.canvasProject)
        }
        if type != .canvasProject {
          if !s.selection.isEmpty { Toggle("Selection only", isOn: $selected) }
          Picker("Scale", selection: $scale) {
            ForEach([0.5, 1.0, 2, 3, 4], id: \.self) { value in
              Text(value.formatted() + "×").tag(value)
            }
          }
          if type == .png, s.board.page.children.contains(where: \.garment) {
            Toggle("Flat artwork", isOn: $flat)
          }
        }
      } footer: {
        if type == .canvasProject {
          Text("Includes all pages, images, rules and conversations.")
        } else if type == .svg {
          Text("Exports editable flat artwork.")
        }
      }
      Button {
        busy = true
        Task { await prepare() }
      } label: {
        if busy {
          ProgressView()
        } else {
          Label("Export \(title)", systemImage: "square.and.arrow.up")
        }
      }
    }
    .disabled(busy)
    .interactiveDismissDisabled(busy)
    .fileExporter(
      isPresented: $exporting, document: file, contentType: type, defaultFilename: title
    ) { result in
      file = nil
      if case .failure(let error) = result { s.issue(error) } else { s.sheet = nil }
    }
  }
  private func prepare() async {
    defer { busy = false }
    do {
      let data: Data
      if type == .canvasProject {
        data = try await s.media.portable(s.doc, client: s.room?.client)
      } else if type == .pdf {
        var groups = [ids]
        if ids.count == 1, let root = s.primary?.node, root["collection"].exists {
          groups = root.children.filter {
            $0["product"].text == root["collection"].text && !$0["hidden"].bool
              && !$0["surface"]["skipped"].bool
          }.map { [$0.id] }
        }
        guard !groups.isEmpty else { throw CanvasIssue("Include at least one page.") }
        var failure: Error?
        data = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 612, height: 792)).pdfData {
          ctx in
          for group in groups {
            do {
              try autoreleasepool {
                let image = try ScenePainter().render(s, selection: group, scale: scale, flat: flat)
                let box = CGRect(
                  x: 0, y: 0, width: image.size.width * 0.75 / scale,
                  height: image.size.height * 0.75 / scale)
                ctx.beginPage(withBounds: box, pageInfo: [:])
                image.draw(in: box)
              }
            } catch {
              failure = error
              break
            }
          }
        }
        if let failure { throw failure }
      } else if type == .svg {
        let result = try Engine.perform(
          s.doc, ["type": "export", "page": s.pageID, "selection": ids, "scale": scale])
        data = try await s.media.exportSVG(result["svg"].text, doc: s.doc, client: s.room?.client)
      } else {
        let generation = s.generation
        _ = try await s.media.load(document: s.doc, client: s.room?.client)
        guard generation == s.generation else {
          throw CanvasIssue("The project changed. Try exporting again.")
        }
        let image = try ScenePainter().render(s, selection: ids, scale: scale, flat: flat)
        guard let bytes = image.pngData() else { throw CanvasIssue("Could not encode this image.") }
        data = bytes
      }
      file = ExportedFile(data)
      exporting = true
    } catch { s.issue(error) }
  }
}
