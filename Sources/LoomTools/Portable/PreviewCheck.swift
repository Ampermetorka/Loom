import Foundation
import LoomCore
@_spi(LoomTools) import LoomUI

public struct LoomPreviewCheck {
    public let rows: [[String: Any]]
    public let issues: [[String: Any]]
    public let milliseconds: Double

    public init(_ view: LoomView, started: Double) {
        milliseconds = (ProcessInfo.processInfo.systemUptime - started) * 1000
        rows = view.inspectionRows()
        issues = LoomElementIndex(rows).validate(safeArea: view.bounds, dark: view.theme.isDark)
    }

    public static func compareSamples(_ samples: [(Document, (LoomTheme) -> LoomUIContext)], themes: [(name: String, theme: LoomTheme)]) throws -> [String: Any] {
        var reports = [[String: Any]]()
        guard !themes.isEmpty, !samples.isEmpty else { throw LoomToolError("Missing sample or themes") }
        func open(_ document: Document, _ context: LoomUIContext) throws -> LoomDeveloperSession {
            try LoomDeveloperSession(document, context: context, registry: context.libraries, scenario: LoomScenario(), diagnostics: nil, recordCalls: false, trust: .user)
        }
        for (name, theme) in themes {
            try autoreleasepool {
                let frames = try samples.map { document, makeContext -> LoomPreviewCheck in
                    let context = makeContext(theme)
                    let start = ProcessInfo.processInfo.systemUptime
                    return LoomPreviewCheck(try open(document, context).view, started: start)
                }
                guard let candidate = frames.last else { throw LoomToolError("No candidate") }
                var result = candidate.compare(with: frames.dropLast().last)
                if let (document, makeContext) = samples.last {
                    let context = makeContext(theme)
                    let budget = try LoomDeveloperSession.measureBudget(document) { try open(document, context) }
                    result["budget"] = budget
                    if budget["passed"] as? Bool != true { result["passed"] = false }
                }
                result["theme"] = name
                reports.append(result)
            }
        }
        return ["passed": reports.allSatisfy { $0["passed"] as? Bool == true }, "previews": reports]
    }

    public func compare(with prior: LoomPreviewCheck?, limit: Double = 500) -> [String: Any] {
        func key(_ row: [String: Any]) -> String { (row["rule"] as? String ?? "") + "/" + (row["element"] as? String ?? "") }
        var remaining = Dictionary(grouping: prior?.issues ?? [], by: key).mapValues(\.count)
        let new = issues.filter { issue in
            let name = key(issue)
            if remaining[name, default: 0] == 0 { return true }
            remaining[name, default: 0] -= 1
            return false
        }
        let passed = new.isEmpty && milliseconds <= limit && rows.last?["more"] == nil
        return ["passed": passed, "newFindings": Array(new.prefix(30)), "firstFrameMs": milliseconds, "limitMs": limit,
                "changes": LoomElementDiff.compare(prior?.rows ?? [], rows)]
    }
}
