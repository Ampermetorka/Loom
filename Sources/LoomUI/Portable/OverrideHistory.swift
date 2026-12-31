import Foundation

public struct LoomOverrideHistory {
    public struct Version {
        public let version: Int
        public let request: String
        public let summary: String
        public let source: String
    }

    public enum Move: Equatable {
        case undo(Int)
        case redo(Int)
        case goto(Int)
    }

    public static let componentsID = "components"

    public let report: [String: Any]
    public let current: Int
    public let versions: [Version]

    package init(_ answer: [String: Any]) {
        report = answer["report"] as? [String: Any] ?? [:]
        current = report["current"] as? Int ?? 0
        let changes = (report["versions"] as? [[String: Any]] ?? []).dropFirst()
        versions = zip(changes, answer["sources"] as? [String] ?? []).map { change, source in
            Version(version: change["version"] as? Int ?? 0, request: change["request"] as? String ?? "", summary: change["summary"] as? String ?? "", source: source)
        }
    }
}
