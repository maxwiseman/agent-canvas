import Foundation
import Security

struct Login: Codable, Equatable {
  let email: String
  let token: String
}

enum SessionVault {
  private static var query: Fields {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: "dev.agentcanvas.ios",
      kSecAttrAccount as String: "canvas-session",
    ]
  }
  static func read() throws -> Login? {
    var attributes = query
    attributes[kSecReturnData as String] = true
    attributes[kSecMatchLimit as String] = kSecMatchLimitOne
    var found: CFTypeRef?
    let status = SecItemCopyMatching(attributes as CFDictionary, &found)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess, let data = found as? Data else {
      throw CanvasIssue("Could not read your session. Unlock the device and try again.")
    }
    return try JSONDecoder().decode(Login.self, from: data)
  }
  static func write(_ login: Login) throws {
    let values: Fields = [
      kSecValueData as String: try JSONEncoder().encode(login),
      kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    ]
    var status = SecItemUpdate(query as CFDictionary, values as CFDictionary)
    if status == errSecItemNotFound {
      status = SecItemAdd(query.merging(values) { _, b in b } as CFDictionary, nil)
    }
    if status != errSecSuccess { throw CanvasIssue("Unable to save your session to Keychain.") }
  }
  static func remove() throws {
    let status = SecItemDelete(query as CFDictionary)
    if status != errSecSuccess && status != errSecItemNotFound {
      throw CanvasIssue("Unable to remove the saved session.")
    }
  }
}

struct ProjectHead: Identifiable {
  let id: String
  let name: String
  let revision: Int
  let date: Date?
  let opened: Date?
  init(_ data: Payload) throws {
    let id = data["id"].text
    guard UUID(uuidString: id) != nil else { throw CanvasIssue("Invalid project identifier.") }
    self.id = id
    name = data.name
    revision = data["revision"].int
    let timestamps = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
    date = try? Date(data["updatedAt"].text, strategy: timestamps)
    opened = try? Date(data["openedAt"].text, strategy: timestamps)
  }
}

@MainActor
final class CanvasClient {
  private static let origin = "https://agent-canvas.maxw.app"
  private static let session: URLSession = {
    let config = URLSessionConfiguration.ephemeral
    config.httpShouldSetCookies = false
    config.httpCookieStorage = nil
    config.requestCachePolicy = .reloadIgnoringLocalCacheData
    config.timeoutIntervalForRequest = 30
    return URLSession(configuration: config)
  }()
  let login: Login
  let cache: MediaCache
  init(_ login: Login) {
    self.login = login
    cache = MediaCache(token: login.token)
  }
  private static func verify(_ response: URLResponse, _ body: Data) throws -> HTTPURLResponse {
    guard let http = response as? HTTPURLResponse else {
      throw CanvasIssue("Unable to contact Agent Canvas.")
    }
    if !(200...299).contains(http.statusCode) {
      let problem = try? Payload(data: body)
      let reason = [problem?["message"].text, problem?["error"].text].compactMap { $0 }.first {
        !$0.isEmpty
      }
      throw CanvasIssue(
        String((reason ?? "Cloud request failed (\(http.statusCode)).").prefix(300)),
        status: http.statusCode)
    }
    return http
  }
  static func connect(email: String, password: String, invite: String?) async throws -> CanvasClient
  {
    let path = invite == nil ? "/api/auth/sign-in/email" : "/api/auth/sign-up/email"
    var request = URLRequest(url: URL(string: origin + path)!)
    request.httpMethod = "POST"
    request.setValue(origin, forHTTPHeaderField: "Origin")
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    var input: Fields = ["email": email, "password": password]
    if let invite {
      input["name"] = String(email.split(separator: "@").first ?? "Designer")
      request.setValue(invite, forHTTPHeaderField: "x-canvas-invite")
    }
    request.httpBody = try Payload(input).encoded()
    let (body, response) = try await session.data(for: request)
    let http = try verify(response, body)
    guard let token = http.value(forHTTPHeaderField: "set-auth-token"), !token.isEmpty else {
      throw CanvasIssue("No session was returned.")
    }
    return CanvasClient(Login(email: email, token: token))
  }
  private func authenticated(_ url: URL) -> URLRequest {
    var req = URLRequest(url: url)
    req.setValue("Bearer " + login.token, forHTTPHeaderField: "Authorization")
    req.setValue(Self.origin, forHTTPHeaderField: "Origin")
    return req
  }
  func socket(project: String) -> URLSessionWebSocketTask {
    let path =
      Self.origin.replacingOccurrences(of: "https://", with: "wss://")
      + "/api/projects/\(project)/room"
    let task = Self.session.webSocketTask(with: authenticated(URL(string: path)!))
    task.maximumMessageSize = 512 * 1024
    return task
  }
  func send(
    _ path: String, method: String = "GET", data: Data? = nil, mime: String = "application/json"
  ) async throws -> Data {
    guard path.hasPrefix("/api/"), let url = URL(string: Self.origin + path) else {
      throw CanvasIssue("Invalid API path.")
    }
    var request = authenticated(url)
    request.httpMethod = method
    request.httpBody = data
    if data != nil { request.setValue(mime, forHTTPHeaderField: "Content-Type") }
    let (bytes, response) = try await Self.session.data(for: request)
    _ = try Self.verify(response, bytes)
    return bytes
  }
  func json(_ path: String, _ method: String = "GET", _ fields: Fields? = nil) async throws
    -> Payload
  {
    let data = try fields.map { try Payload($0).encoded() }
    return try await Payload(data: send(path, method: method, data: data))
  }
  func projects() async throws -> [ProjectHead] {
    try await json("/api/projects")["projects"].array.map(ProjectHead.init)
  }
  func markOpened(_ project: ProjectHead) async throws {
    _ = try await json("/api/projects/" + project.id, "POST", ["action": "open"])
  }
  func change(_ project: ProjectHead, action: ProjectAction, name: String) async throws {
    let path = "/api/projects/" + project.id
    var body: Fields = ["baseRevision": project.revision]
    if action == .delete {
      _ = try await json(path, "DELETE", body)
      return
    }
    body["action"] = action.rawValue
    body["name"] = name
    body["mutationId"] = UUID().uuidString.lowercased()
    if action == .duplicate { body["target"] = UUID().uuidString.lowercased() }
    _ = try await json(path, "POST", body)
  }
  func create(_ document: Payload) async throws -> Payload {
    let id = UUID().uuidString.lowercased()
    return try await json(
      "/api/projects/" + id, "PUT",
      ["baseRevision": 0, "mutationId": UUID().uuidString.lowercased(), "document": document.raw])
  }
  func signOut() async throws {
    await cache.clear()
    _ = try await send("/api/auth/sign-out", method: "POST", data: Data("{}".utf8))
  }
}
