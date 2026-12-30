import Foundation
import LoomCore

public struct LoomOverrideHistory: Equatable {
    public struct Version: Equatable {
        public var version: Int
        public var request: String
        public var date: Date
        public var summary: String
        public var source: String
        public var base: LoomOverrideBase?
        public var baseSource: String
        public var diff: String

        public init(version: Int, request: String, date: Date, summary: String, source: String, base: LoomOverrideBase? = nil, baseSource: String = "", diff: String = "") {
            self.version = version
            self.request = LoomOverrideRecord.bounded(request, LoomOverrideRecord.maxRequest)
            self.date = date
            self.summary = LoomOverrideRecord.bounded(summary, LoomOverrideHistory.maxSummary)
            self.source = source
            self.base = base
            self.baseSource = baseSource
            self.diff = diff
        }
    }

    public enum Move: Equatable {
        case undo(Int)
        case redo(Int)
        case goto(Int)
    }

    public static let format = "loom-override-history-v1"
    public static let fileExtension = "history"
    public static let componentsID = "components"
    public static let maxVersions = 50
    public static let maxBytes = 16 << 20
    public static let maxSummary = 200

    public var id: String
    public var current: Int
    public var created: Date
    public var versions: [Version]

    public init(id: String, current: Int = 0, created: Date, versions: [Version] = []) {
        self.id = id
        self.current = current
        self.created = created
        self.versions = versions
    }

    public var numbers: [Int] { [0] + versions.map { $0.version } }

    public var count: Int { versions.count + 1 }

    private var index: Int { numbers.firstIndex(of: current) ?? 0 }

    public var canUndo: Bool { current != 0 }

    public var canRedo: Bool { index < numbers.count - 1 }

    public func version(_ number: Int) -> Version? {
        versions.first { $0.version == number }
    }

    private static let reportDateFormatter = ISO8601DateFormatter()
    private static let reportDateLock = NSLock()

    public static func reportDate(_ date: Date) -> String {
        reportDateLock.lock()
        defer { reportDateLock.unlock() }
        return reportDateFormatter.string(from: date)
    }

    public static let originalSummary = "Original"

    public var report: [String: Any] {
        let original: [String: Any] = ["version": 0, "request": "", "date": LoomOverrideHistory.reportDate(created), "summary": LoomOverrideHistory.originalSummary]
        let changes = versions.map { version -> [String: Any] in
            ["version": version.version, "request": version.request, "date": LoomOverrideHistory.reportDate(version.date), "summary": version.summary]
        }
        return ["current": current, "versions": [original] + changes]
    }

    public var cursor: [String: Any] {
        ["version": current, "versions": count, "canUndo": canUndo, "canRedo": canRedo]
    }
}
