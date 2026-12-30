@testable import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class GlassGroupJoiningTests: XCTestCase {
    private let frame = CGRect(x: 20, y: 0, width: 20, height: 20)

    func testAGlassTakesTheFirstTierWithRoom() {
        func next(_ rooms: [Bool], blends: Bool = false, covered: Bool = false) -> LoomGlassTierChoice {
            LoomGlassTierChoice.next(blends: blends, tiers: rooms.count, limit: 3, hasRoom: { rooms[$0] }, isCovered: { covered })
        }
        XCTAssertEqual(next([]), .make)
        XCTAssertEqual(next([false, true, true]), .join(1))
        XCTAssertEqual(next([false, false]), .make)
        XCTAssertEqual(next([false, false, false]), .refuse)
        XCTAssertEqual(next([true], covered: true), .refuse)
        XCTAssertEqual(next([], covered: true), .refuse)
        XCTAssertEqual(next([], blends: true, covered: true), .make)
        XCTAssertEqual(next([false, true], blends: true, covered: true), .join(0))
    }

    func testAGlassGoesAboveEveryTierItOverlaps() {
        func next(_ rooms: [Bool]) -> LoomGlassTierChoice {
            LoomGlassTierChoice.next(blends: false, tiers: rooms.count, limit: 3, hasRoom: { rooms[$0] }, isCovered: { false })
        }
        XCTAssertEqual(next([true, false]), .make)
        XCTAssertEqual(next([true, false, true]), .join(2))
        XCTAssertEqual(next([true, true, false]), .refuse)
        XCTAssertEqual(next([false, true, false]), .refuse)
    }

    func testCoverageIsCheckedOnlyWhenATierIsLeft() {
        var asked = 0
        _ = LoomGlassTierChoice.next(blends: false, tiers: 3, limit: 3, hasRoom: { _ in false }, isCovered: { asked += 1; return false })
        _ = LoomGlassTierChoice.next(blends: true, tiers: 1, limit: 3, hasRoom: { _ in false }, isCovered: { asked += 1; return false })
        XCTAssertEqual(asked, 0)
        _ = LoomGlassTierChoice.next(blends: false, tiers: 1, limit: 3, hasRoom: { _ in true }, isCovered: { asked += 1; return false })
        XCTAssertEqual(asked, 1)
    }

    func testNeighboursNeedAGapAndUnplacedOnesDoNotCount() {
        func hasRoom(_ x: CGFloat, spacing: CGFloat) -> Bool {
            LoomGlassTierChoice.hasRoom(for: CGRect(x: 0, y: 0, width: 20, height: 20), beside: [CGRect.null, CGRect(x: x, y: 0, width: 20, height: 20)], spacing: spacing) { $0 }
        }
        XCTAssertFalse(hasRoom(20.4, spacing: 0))
        XCTAssertTrue(hasRoom(20.6, spacing: 0))
        XCTAssertFalse(hasRoom(28.4, spacing: 8))
        XCTAssertTrue(hasRoom(28.6, spacing: 8))
        XCTAssertTrue(LoomGlassTierChoice.hasRoom(for: frame, beside: [CGRect](), spacing: 8) { $0 })
    }
}
