import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class TextInteractionRulesTests: XCTestCase {
    private func snapshot(_ texts: [String]) -> LoomRenderedTextSnapshot {
        let generation = UUID()
        let segments = texts.enumerated().map { index, text in
            LoomRenderedTextSegment(id: LoomRenderedTextID(generation: generation, index: index), text: text, sourceRange: NSRange(location: 0, length: text.utf16.count))
        }
        return LoomRenderedTextSnapshot(generation: generation, segments: segments, omissions: [])
    }

    func testFindIgnoresCaseAndDoesNotOverlap() {
        let found = snapshot(["Aa aA", "none", "🙂 ПРИВЕТ привет"])
        XCTAssertEqual(found.matches("aa").map(\.range), [NSRange(location: 0, length: 2), NSRange(location: 3, length: 2)])
        XCTAssertEqual(found.matches("привет").map(\.range), [NSRange(location: 3, length: 6), NSRange(location: 10, length: 6)])
        XCTAssertEqual(found.matches("привет").map(\.segmentID.index), [2, 2])
        XCTAssertEqual(found.matches("").count, 0)
        XCTAssertTrue(found.isComplete)
    }

    func testFindRectsJoinNeighboursOnOneLineOnly() {
        var group = LoomFindGlyphGroup()
        for (index, place) in [(0, 0), (10, 0), (30, 0), (0, 1), (10, 1)].enumerated() {
            group.append(LoomFindGlyph(range: NSRange(location: index, length: 1), rect: CGRect(x: place.0, y: place.1 * 20, width: 10, height: 15), line: place.1))
        }
        XCTAssertEqual(group.rects(in: NSRange(location: 0, length: 5)), [CGRect(x: 0, y: 0, width: 20, height: 15), CGRect(x: 30, y: 0, width: 10, height: 15), CGRect(x: 0, y: 20, width: 20, height: 15)])
        XCTAssertEqual(group.rects(in: NSRange(location: 1, length: 1)), [CGRect(x: 10, y: 0, width: 10, height: 15)])
        XCTAssertEqual(group.rects(in: NSRange(location: 1, length: 0)), [])
        var backwards = LoomFindGlyphGroup()
        for index in [2, 1, 0] {
            backwards.append(LoomFindGlyph(range: NSRange(location: index, length: 1), rect: CGRect(x: (2 - index) * 10, y: 0, width: 10, height: 15), line: 0))
        }
        XCTAssertEqual(backwards.rects(in: NSRange(location: 0, length: 2)), [CGRect(x: 10, y: 0, width: 20, height: 15)])
    }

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
