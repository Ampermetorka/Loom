import Foundation

public enum LoomOverrideOutcome: Equatable {
    case current
    case reapplied
    case pending(String)
    case failed(String)
    case skipped(String)
}

struct LoomOverrideReconciliationPolicy {
    static let maxOverrides = 64
    static let sourceUnavailable = "the new screen's source is not available yet"

    let stored: LoomOverrideRecord?
    let hash: String

    private var record: LoomOverrideRecord? {
        stored.flatMap { $0.source == hash ? $0 : nil }
    }

    func outcome(for current: LoomOverrideBase) -> LoomOverrideOutcome? {
        guard let record else { return nil }
        if record.state == .failed { return .failed(record.reason) }
        if record.state.isActive, record.base?.isSameScreen(as: current) == true { return .current }
        return nil
    }
}
