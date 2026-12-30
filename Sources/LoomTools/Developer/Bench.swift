import Foundation
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI

extension LoomDeveloperTools {
    func benchSnapshots(_ document: Document, scenario: LoomScenario, id: String, into folder: URL) throws {
        var scenario = scenario
        for dark in [false, true] {
            scenario.theme = dark ? "dark" : "light"
            let file = folder.appendingPathComponent("\(id)-\(dark ? "night" : "day").png")
            _ = try autoreleasepool { try shotSummary(document, scenario: scenario, name: "default", dark: dark, to: file) }
        }
    }
}

extension LoomDeveloperTools {
    public func budget(_ screen: URL, scenario name: String? = nil) throws -> [String: Any] {
        let scenario = try LoomScenarioFile.load(beside: screen).resolve(name)
        let document = try compile(screen)
        return try measureBudget(document, file: screen, scenario: scenario, registry: registry, trust: trust)
    }
}

extension LoomProfileReport {
    public func summary(top: Int) -> String {
        summary(top: top, unavailableReason: LoomProcessLoad.unavailableReason)
    }
}

extension LoomDeveloperTools {
    public func profile(_ screen: URL, scenario name: String? = nil) throws -> LoomProfileReport {
        let scenario = try LoomScenarioFile.load(beside: screen).resolve(name)
        let document = try compile(screen)
        return try Self.profile(document, context: context(for: scenario), scenario: scenario, name: name ?? "default", libraries: registry, trust: trust)
    }

    static func profile(_ document: Document, context: LoomUIContext, scenario: LoomScenario, name: String, libraries: LoomLibraries, trust: LoomTrust = .app) throws -> LoomProfileReport {
        let hooks = LoomProfileHooks<LoomDeveloperSession>(
            make: { diagnostics, profiler in
                try LoomDeveloperSession(document, context: context, registry: libraries, scenario: scenario,
                                         diagnostics: diagnostics, recordCalls: false, trust: trust, profiler: profiler)
            },
            counts: { ($0.view.automationLayerCount(), 0) },
            renderPasses: { $0.view.renderPasses },
            instructions: { LoomProcessLoad.sample(includingHeap: false)?["instructions"] }
        )
        return try LoomProfileReport.measure(document: document, scenario: scenario, name: name, hooks: hooks)
    }
}
