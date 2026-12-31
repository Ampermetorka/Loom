@testable import LoomCore
import XCTest

final class CodeEntryRulesTests: XCTestCase {
    func testResizeToZeroOrNegativeClearsFocusWithoutUnderflow() {
        var entry = LoomCodeEntry()
        entry.resize(to: 4)
        entry.focused = 2
        _ = entry.set(7, at: 0)

        entry.resize(to: 0)
        XCTAssertTrue(entry.digits.isEmpty)
        XCTAssertNil(entry.focused)

        entry.resize(to: 3)
        entry.focused = 2
        entry.resize(to: -5)
        XCTAssertTrue(entry.digits.isEmpty)
        XCTAssertNil(entry.focused)
    }

    func testShowKeepsFocusAndEmptyCellsOnUnchangedCode() {
        var entry = LoomCodeEntry()
        entry.resize(to: 4)
        entry.focused = 3

        entry.show("12")
        XCTAssertEqual(entry.digits, [1, 2, nil, nil])
        XCTAssertEqual(entry.code, "12")
        XCTAssertEqual(entry.focused, 2)

        entry.focused = 3
        entry.show("1-2")
        XCTAssertEqual(entry.digits, [1, 2, nil, nil])
        XCTAssertEqual(entry.focused, 3)

        XCTAssertEqual(entry.caret, 2)
        XCTAssertEqual(entry.cell(at: 2), 3)
        XCTAssertEqual(entry.cell(at: 0), 0)
        XCTAssertEqual(entry.cell(at: 1), 1)
        XCTAssertEqual(LoomCodeEntry.sanitized("a1b2c3d4e5", limit: 4), "1234")
    }
}
