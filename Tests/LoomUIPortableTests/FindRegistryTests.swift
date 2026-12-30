import XCTest
@testable import LoomUI

final class FindRegistryTests: XCTestCase {
    private struct Entry {
        let sourceRange: NSRange
        let glyphs: LoomFindGlyphGroup
    }

    private func glyphs(_ locations: [Int]) -> LoomFindGlyphGroup {
        var group = LoomFindGlyphGroup()
        for location in locations {
            group.append(LoomFindGlyph(range: NSRange(location: location, length: 1), rect: CGRect(x: location * 10, y: 0, width: 10, height: 10), line: 0))
        }
        return group
    }

    private func filled() -> (registry: FindRegistry<Entry>, segments: [LoomRenderedTextSegment]) {
        var registry = FindRegistry<Entry>()
        let segments = registry.add(glyphs([0, 1, 2, 5, 6]), of: "abcdefg", entry: Entry.init)
        return (registry, segments)
    }

    func testVisiblePiecesOfATextBecomeSegments() {
        let (registry, segments) = filled()
        XCTAssertEqual(segments.map(\.text), ["abc", "fg"])
        XCTAssertEqual(segments.map(\.id.index), [0, 1])
        XCTAssertEqual(registry.entries.map(\.sourceRange), [NSRange(location: 0, length: 3), NSRange(location: 5, length: 2)])
    }

    func testTextsThatCannotBeReadAreReported() {
        let clip = CGRect(x: 0, y: 0, width: 5, height: 5)
        func omission(_ facts: FindTextFacts, clip: CGRect? = clip) -> LoomRenderedTextSnapshot.Omission? { facts.omission { clip }.omitted }
        XCTAssertEqual(FindTextFacts().omission { clip }.clip, clip)
        XCTAssertNil(omission(FindTextFacts()))
        XCTAssertEqual(omission(FindTextFacts(), clip: nil), .unsupportedContent)
        XCTAssertEqual(omission(FindTextFacts(isPlain: false)), .unsupportedContent)
        XCTAssertEqual(omission(FindTextFacts(isDisplayed: false)), .unrealizedContent)
        XCTAssertEqual(omission(FindTextFacts(isLaidOut: false)), .unrealizedContent)
        XCTAssertNil(omission(FindTextFacts(isEmpty: true, isDisplayed: false)))
        XCTAssertNil(omission(FindTextFacts(isLaidOut: false, isSecret: true)))
        XCTAssertNil(FindTextFacts(isSecret: true).omission { clip }.clip)
    }
}
