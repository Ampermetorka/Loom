import Foundation
@testable import LoomUI
import XCTest

final class WritingDirectionTests: XCTestCase {
    func testParagraphContentsLeaveOutTheLineEnd() {
        let text = "ab\ncd\r\n\nef" as NSString
        func contents(_ index: Int) -> NSRange? { LoomWritingDirection.paragraphContents(text, at: index) }
        XCTAssertEqual(contents(0), NSRange(location: 0, length: 2))
        XCTAssertEqual(contents(2), NSRange(location: 0, length: 2))
        XCTAssertEqual(contents(3), NSRange(location: 3, length: 2))
        XCTAssertEqual(contents(7), NSRange(location: 7, length: 0))
        XCTAssertEqual(contents(10), NSRange(location: 8, length: 2))
        XCTAssertNil(contents(-1))
        XCTAssertNil(contents(11))
        XCTAssertNil(LoomWritingDirection.paragraphContents("ab\n", at: 3))
        XCTAssertNil(LoomWritingDirection.paragraphContents("", at: 0))
    }
}
