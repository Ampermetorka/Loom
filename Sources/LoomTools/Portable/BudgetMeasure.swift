import Foundation
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDeveloperTools {
    @_spi(LoomDesktop) public static func measureBudget<Session: LoomTestScreen>(
        _ document: Document, file: URL?, scenario: LoomScenario, repetitions: Int = 3,
        prepareMs: (Session) -> Double, open: () throws -> Session
    ) throws -> [String: Any] {
        var request: [String: Any] = ["kind": document.meta["presentation"]?.asString ?? "screen"]
        if let file { request["file"] = file.path }
        _ = try LoomToolRequest.run("budget", request)
        try autoreleasepool { _ = try open() }
        var scrolled = false
        let samples = try (0..<max(1, repetitions)).map { _ in
            try autoreleasepool { () throws -> [String: Double] in
                LoomProcessLoad.commitFrame()
                let memory = LoomProcessLoad.footprintKB(), cpu = LoomProcessLoad.cpuMilliseconds(), start = LoomHostClock.now
                let session = try open()
                LoomProcessLoad.commitFrame()
                let first = (LoomHostClock.now - start) * 1000
                var peak = LoomProcessLoad.footprintKB()
                try session.playScenario()
                var frames = [Double]()
                func frame(_ action: () throws -> Void) rethrows {
                    let begin = LoomHostClock.now
                    try action()
                    LoomProcessLoad.commitFrame()
                    frames.append((LoomHostClock.now - begin) * 1000)
                    peak = max(peak, LoomProcessLoad.footprintKB())
                }
                if let scroll = session.firstScrollable(includeHorizontal: false) {
                    scrolled = true
                    for step in 0..<12 { frame { session.scroll(scroll, by: step < 6 ? 37 : -37); session.update() } }
                }
                if scenario.update.isEmpty {
                    var next: Session?
                    try frame { next = try open() }
                    withExtendedLifetime(next) {}
                } else { try frame { try session.set(scenario.update) } }
                let cpuTime = max(0, LoomProcessLoad.cpuMilliseconds() - cpu)
                var values = ["cpuMs": cpuTime, "firstFrameMs": first, "prepareMs": prepareMs(session),
                              "frameMs": frames.max() ?? 0, "hitches": Double(frames.filter { $0 > 1000 / 60 }.count)]
                if memory > 0, peak > 0 { values["memoryMB"] = max(0, peak - memory) / 1024 }
                return values
            }
        }
        request["samples"] = samples
        var result: [String: Any]
        do {
            let data = try LoomToolRequest.run("budget", request)
            guard let report = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw LoomToolError("invalid budget report") }
            result = report
        } catch {
            result = ["passed": false, "regressions": [String(describing: error)]]
        }
        result["scroll"] = scrolled
        result["switch"] = scenario.update.isEmpty ? "reopen" : "mock update"
        return result
    }

    func measureBudget(_ document: Document, file: URL?, scenario: LoomScenario, registry: LoomLibraries, trust: LoomTrust, repetitions: Int = 3, preview: LoomUIContext? = nil) throws -> [String: Any] {
        let context = preview ?? context(for: scenario)
        return try Self.measureBudget(document, file: file, scenario: scenario, repetitions: repetitions, prepareMs: \.prepareMs) {
            try LoomDeveloperSession(document, context: context, registry: registry, scenario: scenario, diagnostics: nil, recordCalls: false, trust: trust)
        }
    }
}
