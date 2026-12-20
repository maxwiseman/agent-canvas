import SwiftUI

struct AccountForm: View {
  let s: Studio?
  @Environment(Library.self) private var library
  @State private var email = ""
  @State private var password = ""
  @State private var invite = ""
  @State private var create = false
  @State private var reauth = false
  private var canSubmit: Bool {
    !email.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !password.isEmpty
      && (!create || password.count >= 8 && !invite.isEmpty)
  }
  var body: some View {
    Form {
      if let client = library.client, !reauth {
        Section {
          Label(client.login.email, systemImage: "person.crop.circle")
          if s != nil { Button("Projects") { library.home() } }
          Button("Reconnect") {
            email = client.login.email
            reauth = true
          }
        }
        Button("Sign out", role: .destructive) { library.signOut() }
      } else {
        if !reauth {
          Picker("Account", selection: $create) {
            Text("Sign in").tag(false)
            Text("Create account").tag(true)
          }.pickerStyle(.segmented).listRowBackground(Color.clear).listRowInsets(EdgeInsets())
        }
        Section {
          TextField("Email", text: $email)
            .textContentType(.emailAddress).keyboardType(.emailAddress).textInputAutocapitalization(
              .never
            )
            .autocorrectionDisabled().disabled(reauth)
          SecureField(create ? "Password · 8 or more characters" : "Password", text: $password)
            .textContentType(create ? .newPassword : .password)
          if create {
            SecureField("Invite code", text: $invite).textInputAutocapitalization(.never)
              .autocorrectionDisabled()
          }
        } footer: {
          if create {
            Text("An invitation is required to create an account.")
          } else {
            Text(
              "Sign in to sync your work and run cloud agents. Your local projects stay on this device until you save them to cloud."
            )
          }
        }
        Button(create ? "Create account" : "Sign in") {
          library.signIn(
            email: email, password: password,
            invite: create ? invite.trimmingCharacters(in: .whitespacesAndNewlines) : nil)
        }.disabled(!canSubmit)
      }
    }.onDisappear {
      password = ""
      invite = ""
    }
  }
}

struct SyncForm: View {
  let s: Studio
  @Environment(Library.self) private var library
  @State private var confirming = false
  var body: some View {
    Form {
      if let room = s.room {
        Section(s.doc.name) {
          Label(room.status, systemImage: room.issue == nil ? "icloud" : "exclamationmark.icloud")
          LabeledContent("Revision", value: String(room.revision))
          LabeledContent("Connection", value: room.live ? "Live" : "On demand")
          if let issue = room.issue { Text(issue).font(.subheadline) }
          if !room.conflict {
            Button("Sync now") {
              library.perform {
                room.activity()
                try await room.flush()
              }
            }
          }
          Button("Version history") { s.sheet = .history }
          Button("Account") { s.sheet = .account }
        }
        Section {
          Button("Save a cloud copy") { library.uploadCopy() }
          Button("Export a copy") { s.sheet = .export }
          if room.conflict || room.issue != nil {
            Button("Discard local edits", role: .destructive) { confirming = true }
              .confirmationDialog(
                "Replace unsynced edits with the cloud version?", isPresented: $confirming,
                titleVisibility: .visible
              ) {
                Button("Discard local edits", role: .destructive) { library.discardLocalEdits() }
              }
          }
        }
      }
    }
  }
}

struct HistoryForm: View {
  let s: Studio
  @Environment(Library.self) private var library
  @State private var revision = 1
  @State private var confirm = false
  var body: some View {
    Form {
      if let room = s.room {
        Section {
          LabeledContent("Current revision", value: String(room.revision))
          if room.revision > 1 {
            Stepper("Earlier revision · \(revision)", value: $revision, in: 1...(room.revision - 1))
            Button("Restore revision") { confirm = true }
              .disabled(room.conflict || revision >= room.revision)
              .confirmationDialog(
                "Restore revision \(revision)?", isPresented: $confirm, titleVisibility: .visible
              ) {
                Button("Restore") { restore(room, earlier: revision) }
              }
          }
        } footer: {
          Text(
            room.revision <= 1
              ? "This is the first revision." : "Restoring adds a new revision. You can undo it.")
        }
      }
    }.onAppear { revision = max(1, (s.room?.revision ?? 1) - 1) }
  }
  private func restore(_ room: ProjectRoom, earlier: Int) {
    library.perform {
      try await room.flush()
      let version = s.generation
      let saved = try await room.client.json(room.path + "?revision=\(earlier)")["document"]
      guard library.studio === s, version == s.generation, !room.conflict else {
        throw CanvasIssue("The project changed. Try restoring again.")
      }
      try s.commit(saved, page: s.pageID, selecting: s.selection)
      s.sheet = nil
      s.fit()
    }
  }
}
