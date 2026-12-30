import XCTest
import LoomCompiler
import LoomCore

final class PageRulesTests: XCTestCase {
    func testAPageOpensOnlyUnderItsRules() throws {
        let document = try LoomCompiler.compile("Text(\"a\")")
        XCTAssertNil(LoomRustSession(document: document, pageRules: "widget").exceeded)
        XCTAssertEqual(LoomRustSession(document: document, pageRules: "nope").exceeded, "unknown rule set nope")
    }
}
