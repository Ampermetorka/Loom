import XCTest
@testable import LoomCore

final class TextFilterTests: XCTestCase {
    func testTextFilterKeepsDistinctUnicodePatternSpellings() {
        for (first, second) in [("\u{00E9}", "e\u{0301}"), ("o\u{0308}", "\u{00F6}")] {
            for _ in 0..<2 {
                XCTAssertTrue(LoomTextFilter.allows(first, first))
                XCTAssertTrue(LoomTextFilter.allows(second, second))
                XCTAssertFalse(LoomTextFilter.allows(first, second))
                XCTAssertFalse(LoomTextFilter.allows(second, first))
            }
        }
    }

    func testTextFilterAcceptsOnlyCompleteRepeats() {
        XCTAssertTrue(LoomTextFilter.allows("ab|c", "abcab"))
        XCTAssertFalse(LoomTextFilter.allows("ab|c", "abca"))
        XCTAssertFalse(LoomTextFilter.allows("[0-9]*", "a"))
        XCTAssertTrue(LoomTextFilter.allows("[", "unchanged"))
        XCTAssertTrue(LoomTextFilter.allows("[0-9]", "42\n"))
        XCTAssertTrue(LoomTextFilter.allows("[#0-9a-fA-F]", "#a1F"))
        XCTAssertFalse(LoomTextFilter.allows("[#0-9a-fA-F]", "#g"))
        XCTAssertTrue(LoomTextFilter.allows("[^\\n\\r]", "one line"))
        XCTAssertFalse(LoomTextFilter.allows("[^\\n\\r]", "two\nlines"))
        XCTAssertTrue(LoomTextFilter.allows("[0-9.,]", "1,5.0"))
        XCTAssertFalse(LoomTextFilter.allows("[0-9.]", "1,5"))
        XCTAssertTrue(LoomTextFilter.allows("[0-9]", "42\r\n"))
        XCTAssertFalse(LoomTextFilter.allows("[0-9]", "٤٢"))
        XCTAssertEqual(LoomTextFilter.admitted("٤٢", by: "[0-9]"), "42")
        XCTAssertEqual(LoomTextFilter.admitted("42\r\n", by: "[0-9]"), "42\r\n")
        XCTAssertFalse(LoomTextFilter.allows("[^\\n\\r]", "one\u{1}"))
        XCTAssertEqual(LoomTextFilter.admitted("one\u{1}", by: "[^\\n\\r]"), "one")
    }
}
