import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class PluginSecurityTests: XCTestCase {
    func testAShortenedJournalEntryKeepsWholeCharacters() throws {
        let scope = LoomDocumentScope()
        let libraries = scope.libraries()
        let document = try LoomCompiler.compile("""
        import journal
        on log(value) { journal.print(value) }
        Text("")
        """, libraries: libraries, trust: .user)
        let runtime = LoomRustSession(document: document, libraries: libraries, trust: .user)
        runtime.handle("log", [.string(String(repeating: "\u{20AC}", count: 700))])
        XCTAssertEqual(scope.journalEntries, [String(repeating: "\u{20AC}", count: 682)])
    }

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
