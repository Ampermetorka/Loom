import Foundation
@testable import LoomUI
import XCTest

final class TextInteractionRulesTests: XCTestCase {
    func testFindSegmentsSplitAtGaps() {
        var group = LoomFindGlyphGroup()
        for location in [0, 1, 5, 6] {
            group.append(LoomFindGlyph(range: NSRange(location: location, length: 1), rect: CGRect(x: location * 10, y: 0, width: 10, height: 15), line: 0))
        }
        var ranges: [NSRange] = []
        group.forEachSegment { range, _ in ranges.append(range) }
        XCTAssertEqual(ranges, [NSRange(location: 0, length: 2), NSRange(location: 5, length: 2)])
    }

    func testARangeStaysInsideItsText() {
        let range = NSRange(location: 5, length: 3)
        XCTAssertTrue(LoomTextSelectionRules.holds(range, length: 8))
        XCTAssertFalse(LoomTextSelectionRules.holds(range, length: 7))
        XCTAssertFalse(LoomTextSelectionRules.holds(LoomTextSelectionRules.none, length: 7))
    }
}
