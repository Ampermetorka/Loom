import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class ValueChangeTests: XCTestCase {
    func testAValueThatChangesWithTheEnvironmentAsksForAnUpdate() throws {
        final class Delegate: LoomRuntimeDelegate {
            var flushes = 0
            func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) { flushes += 1 }
            func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [Value]) {}
            func loomRuntimeWillScheduleActions(_ runtime: LoomRustSession) {}
        }
        let doc = try LoomCompiler.compile("state runs = 0\nText(\"x\").onChange(of: l10n(\"Key\")) { runs += 1 }")
        let strings = DefaultEnvironment(strings: ["Key": "one"])
        let rt = LoomRustSession(document: doc, environment: strings, trust: .app)
        _ = rt.flush()
        let delegate = Delegate()
        rt.delegate = delegate
        strings.strings["Key"] = "two"
        rt.refreshEnvironment()
        XCTAssertGreaterThan(delegate.flushes, 0)
        _ = rt.flush()
        XCTAssertEqual(rt.value(of: "runs"), .int(1))
    }
}
