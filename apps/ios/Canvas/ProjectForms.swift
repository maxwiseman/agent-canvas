import SwiftUI

struct BrowserAccount: View {
  @Environment(Library.self) private var library
  @Environment(\.dismiss) private var dismiss
  var body: some View {
    NavigationStack {
      AccountForm(s: nil)
        .navigationTitle("Cloud account").navigationBarTitleDisplayMode(.inline)
        .toolbar {
          ToolbarItem(placement: .cancellationAction) {
            Button("Close", systemImage: "xmark") { dismiss() }
          }
          if library.busy { ToolbarItem(placement: .confirmationAction) { ProgressView() } }
        }
        .modifier(ProjectOperation())
    }
    .onChange(of: library.client?.login) { _, _ in dismiss() }
  }
}

struct ProjectOperation: ViewModifier {
  @Environment(Library.self) private var library
  func body(content: Content) -> some View {
    content.disabled(library.busy)
      .interactiveDismissDisabled(library.busy)
      .alert(
        "Projects",
        isPresented: Binding(
          get: { library.failure != nil }, set: { if !$0 { library.failure = nil } })
      ) {
        Button("OK", role: .cancel) {}
      } message: {
        Text(library.failure ?? "")
      }
  }
}

struct ProjectNameForm: View {
  let project: BrowserProject
  let action: ProjectAction
  @Environment(Library.self) private var library
  @Environment(\.dismiss) private var dismiss
  @FocusState private var focus: Bool
  @State private var title: String
  init(project: BrowserProject, action: ProjectAction) {
    self.project = project
    self.action = action
    _title = State(initialValue: project.name + (action == .duplicate ? " copy" : ""))
  }
  private var valid: Bool { BrowserName.valid(title) }
  private func save() {
    guard valid else { return }
    library.change(
      project, action: action, name: title.trimmingCharacters(in: .whitespacesAndNewlines)
    ) { dismiss() }
  }
  var body: some View {
    NavigationStack {
      Form {
        TextField("Project name", text: $title).autocorrectionDisabled().focused($focus).onSubmit(
          save)
      }
      .navigationTitle(action == .rename ? "Rename project" : "Duplicate project")
      .navigationBarTitleDisplayMode(.inline)
      .toolbar {
        ToolbarItem(placement: .cancellationAction) {
          Button("Cancel", systemImage: "xmark") { dismiss() }
        }
        ToolbarItem(placement: .confirmationAction) {
          if library.busy {
            ProgressView()
          } else {
            Button(action == .rename ? "Save" : "Duplicate", action: save).disabled(!valid)
          }
        }
      }
      .modifier(ProjectOperation())
      .onAppear { focus = true }
    }.presentationDetents([.medium])
  }
}

enum BrowserName {
  static func valid(_ text: String) -> Bool {
    let name = text.trimmingCharacters(in: .whitespacesAndNewlines)
    return !name.isEmpty && name.utf8.count <= 256 && name.utf16.count <= 128
      && name.rangeOfCharacter(from: .controlCharacters) == nil
  }
}
