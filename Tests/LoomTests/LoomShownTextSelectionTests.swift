import Foundation
import LoomCore
import XCTest

final class LoomShownTextSelectionTests: XCTestCase {
    func testCopyRejectsInvalidOffsetsAndSplitScalarsWithoutRounding() {
        let text = "a🙂e\u{301}\r\nz"
        XCTAssertEqual(LoomShownTextSelection.copy(in: text, utf8: 1..<5), "🙂")
        XCTAssertEqual(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: 1, length: 2)), "🙂")
        XCTAssertEqual(LoomShownTextSelection.copy(in: text, utf8: 6..<8), "\u{301}")
        XCTAssertEqual(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: 4, length: 1)), "\u{301}")
        XCTAssertNil(LoomShownTextSelection.copy(in: text, utf8: 2..<5))
        XCTAssertNil(LoomShownTextSelection.copy(in: text, utf8: 1..<4))
        XCTAssertNil(LoomShownTextSelection.copy(in: text, utf8: -1..<2))
        XCTAssertNil(LoomShownTextSelection.copy(in: text, utf8: 0..<Int.max))
        XCTAssertNil(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: 2, length: 1)))
        XCTAssertNil(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: 1, length: 1)))
        XCTAssertNil(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: NSNotFound, length: 0)))
        XCTAssertNil(LoomShownTextSelection.copy(in: text as NSString, utf16: NSRange(location: 2, length: Int.max)))
        XCTAssertEqual(LoomShownTextSelection.copy(in: text, utf8: 5..<5), "")
        XCTAssertEqual(LoomShownTextSelection.copy(in: "", utf16: NSRange(location: 0, length: 0)), "")
    }
}
