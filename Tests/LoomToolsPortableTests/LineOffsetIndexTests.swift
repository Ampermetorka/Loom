import Foundation
@testable import LoomTools
import XCTest

final class LineOffsetIndexTests: XCTestCase {
    private func index(_ text: String) -> LineOffsetIndex {
        var index = LineOffsetIndex()
        index.rebuild(text)
        return index
    }

    func testLineOffsetsCountUTF16Units() {
        let lines = index("a🐈\r\nbc\n")
        XCTAssertEqual(lines.starts, [0, 5, 8])
        XCTAssertTrue(lines.mayContainNonASCII)
        for (offset, line) in [(-3, 1), (0, 1), (4, 1), (5, 2), (7, 2), (8, 3)] {
            XCTAssertEqual(lines.line(forOffset: offset), line, "\(offset)")
        }
        XCTAssertEqual(lines.line(forOffset: 100), 3)
        XCTAssertEqual([0, 1, 2, 3, 9].map(lines.offset(forLine:)), [0, 0, 5, 8, 8])
        XCTAssertEqual(index("").lineCount, 1)
        XCTAssertFalse(index("abc").mayContainNonASCII)
    }

}
