import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class PluginSecurityTests: XCTestCase {
    func testRestrictedLibrariesBindOnlyGrantedNames() {
        let scope = LoomDocumentScope()
        let libraries = scope.libraries(from: .standard, grants: ["time.sleep"])
        XCTAssertNotNil(libraries.function("time.sleep", kind: .async))
        XCTAssertNil(libraries.function("time.cancelAwaits", kind: .action))
        XCTAssertNotNil(libraries.function("events.send", kind: .action))
        XCTAssertNotNil(libraries.function("journal.print", kind: .action))
    }

    func testStateMemoryLimitCountsTheAttributesOfRichText() throws {
        var run = LoomRun(location: 0, length: 1)
        run.link = String(repeating: "x", count: 100_000)
        var quote = LoomQuote(id: "", color: .token("accent"))
        quote.header = String(repeating: "h", count: 50_000)
        run.quote = quote
        let value = Value.spans(LoomParsedSpans(LoomRichText(string: "a", runs: [run])))
        XCTAssertGreaterThan(try XCTUnwrap(LoomRuntimeLimits.externalSize(value)), 150_000)
        XCTAssertNil(LoomRuntimeLimits.externalSize(value, byteLimit: 100_000))
        XCTAssertNil(LoomRuntimeLimits.externalSize(.list(Array(repeating: value, count: 200))))
    }
}
