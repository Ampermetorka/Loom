import Foundation
@_spi(LoomTools) import LoomCore
@_spi(LoomTools) import LoomUI

/// The same questions put to the Rust runner in loom-bridge, which holds it with the feature
/// `page-tests`. `source` is the text of the screen under test, and the functions of `registry`
/// written in Swift are asked on this thread as the page calls them, and so are the translations,
/// formats and text sizes of `context`.
public extension LoomDeveloperTools {
    /// The tests of `fixture`, run on `source` with the scenarios beside the fixture.
    func runnerTest(fixture: URL, source: String, registry: LoomLibraries, trust: LoomTrust = .app,
                    invoke: Value? = nil, filter: String? = nil, prelude: String? = nil,
                    context: LoomUIContext? = nil) throws -> LoomTestReport {
        var fields: [String: Any] = ["path": fixture.path]
        fields["invoke"] = invoke?.json
        fields["filter"] = filter
        let report = try run("test", fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
        return try JSONDecoder().decode(LoomTestReport.self, from: report)
    }

    /// What `screen`, with the text `source`, costs in one scenario against its budget.
    func runnerBudget(screen: URL, source: String, registry: LoomLibraries, trust: LoomTrust = .app,
                      scenario: String? = nil, prelude: String? = nil, context: LoomUIContext? = nil) throws -> [String: Any] {
        var fields: [String: Any] = ["path": screen.path]
        fields["scenario"] = scenario
        let report = try run("measureBudget", fields, source: source, registry: registry, trust: trust, prelude: prelude, context: context)
        guard let budget = try JSONSerialization.jsonObject(with: report) as? [String: Any] else { throw LoomToolError("The budget report could not be read") }
        return budget
    }

    private func run(_ operation: String, _ fields: [String: Any], source: String, registry: LoomLibraries,
                     trust: LoomTrust, prelude: String?, context: LoomUIContext?) throws -> Data {
        var request = try LoomToolRequest.environment(registry, prelude: prelude ?? profile.prelude)
        request.merge(fields) { _, new in new }
        request["source"] = source
        request["strings"] = strings
        request["trust"] = trust == .app ? "app" : trust == .user ? "user" : "untrusted"
        if let root, let themes = profile.tooling.themeDirectory { request["themes"] = root.appendingPathComponent(themes).path }
        let context = context ?? self.context(for: LoomScenario())
        let host = LoomFunctionHost(libraries: registry, environment: context.makeEnvironment(), text: TextSystem(theme: context.theme))
        request["host"] = host.id.map { Int($0) }
        request["measures"] = host.measures
        return try withExtendedLifetime(host) { try LoomToolRequest.run(operation, request) }
    }
}
