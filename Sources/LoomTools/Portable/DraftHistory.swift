import Foundation

public final class LoomDraftHistory {
    private let owner = UUID().uuidString

    public init() {}

    deinit { _ = try? run("draft forget", nil) }

    private func run(_ op: String, _ url: URL?, _ fields: [String: Any?] = [:]) throws -> [String: Any] {
        let draft: [String: Any?] = ["op": op, "owner": owner, "file": url?.path, "id": url?.deletingPathExtension().lastPathComponent, "now": Date().timeIntervalSince1970]
        let answer = try LoomToolRequest.run("edits", ["screen": draft.merging(fields) { $1 }.compactMapValues { $0 }])
        return try JSONSerialization.jsonObject(with: answer) as? [String: Any] ?? [:]
    }

    public func remove(_ url: URL) { _ = try? run("draft forget", url) }

    public func report(_ url: URL, original: Data) -> [String: Any] {
        (try? run("draft report", url, ["original": String(decoding: original, as: UTF8.self)]))?["report"] as? [String: Any] ?? [:]
    }

    public func restore(_ url: URL, original: Data, method: String, params: [String: String], probe: (String, String) -> Void = { _, _ in }) throws -> Data? {
        let move = try run("draft move", url, ["original": String(decoding: original, as: UTF8.self), "method": method, "params": params])
        guard let source = move["candidate"] as? String else { return nil }
        if let title = move["title"] as? String, let request = move["request"] as? String,
           let kind = ["skin_override": "component", "skin_add_screen": "screen"][request] { probe(kind, title) }
        return Data(source.utf8)
    }

    public func save(_ url: URL, original: Data?, candidate: Data, method: String, params: [String: String], write: () throws -> Void) throws -> [String: Any] {
        let fields: [String: Any?] = ["original": original.map { String(decoding: $0, as: UTF8.self) }, "source": String(decoding: candidate, as: UTF8.self), "method": method, "params": params]
        _ = try run("draft check", url, fields)
        try write()
        return try run("draft save", url, fields)["cursor"] as? [String: Any] ?? [:]
    }
}
