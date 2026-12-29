import XCTest
@testable import LoomUI

final class RenderedTextSnapshotTests: XCTestCase {
    func testMatchesUseSegmentLocalUTF16RangesWithoutOverlap() {
        let generation = UUID()
        let first = LoomRenderedTextID(generation: generation, index: 0)
        let second = LoomRenderedTextID(generation: generation, index: 1)
        let snapshot = LoomRenderedTextSnapshot(generation: generation, segments: [
            LoomRenderedTextSegment(id: first, text: "😀AaA", sourceRange: NSRange(location: 7, length: 5)),
            LoomRenderedTextSegment(id: second, text: "aaAA", sourceRange: NSRange(location: 20, length: 4))
        ], omissions: [])
        XCTAssertTrue(snapshot.matches("").isEmpty)
        XCTAssertEqual(snapshot.matches("aa"), [
            LoomRenderedTextMatch(segmentID: first, range: NSRange(location: 2, length: 2)),
            LoomRenderedTextMatch(segmentID: second, range: NSRange(location: 0, length: 2)),
            LoomRenderedTextMatch(segmentID: second, range: NSRange(location: 2, length: 2))
        ])
    }
}
