#if DEBUG && os(macOS)
import AppKit
import LoomCore
@testable import LoomUI
import XCTest

final class RustFirstBounceTests: XCTestCase {
    private func withList(rows: Int, opensAtEnd: Bool = false, _ body: (EventStage, Element, () -> CGFloat?) throws -> Void) throws {
        try EventStage.open(.list((0 ..< rows).map { 30 + $0 % 7 * 5 }, opensAtEnd: opensAtEnd), in: .rust) { stage in
            try body(stage, stage.element(.scroll)) { stage.view.rustPage?.firstVisibleRow()?.place }
        }
    }

    private func pull(_ stage: EventStage, _ scroll: Element, by distance: CGFloat, atEnd: Bool = false) {
        let edge = atEnd ? scroll.maxScrollOffset : 0
        stage.view.layerScrollMotion.place(scroll, edge + distance)
        stage.show()
        XCTAssertEqual(scroll.overscroll, distance)
    }

    private func checkPulls(_ distances: [CGFloat], rows: Int = 300, opensAtEnd: Bool = false) throws {
        try withList(rows: rows, opensAtEnd: opensAtEnd) { stage, scroll, place in
            XCTAssertEqual(scroll.scrollOffset.y, opensAtEnd ? scroll.maxScrollOffset : 0)
            XCTAssertTrue(rows > 3 ? scroll.maxScrollOffset > 1000 : scroll.maxScrollOffset == 0)
            let rest = try XCTUnwrap(place())
            for distance in distances {
                pull(stage, scroll, by: distance, atEnd: opensAtEnd)
                XCTAssertEqual(try XCTUnwrap(place()), rest - distance, "\(distance)")
            }
        }
    }

    func testAFreshListFollowsAPullAtItsTop() throws { try checkPulls([-2, -40, -182, -15, 0]) }
    func testAListOpenedAtItsEndFollowsAPullThere() throws { try checkPulls([2, 40, 182, 15, 0], opensAtEnd: true) }
    func testAListShorterThanItsWindowFollowsAPullBothWays() throws { try checkPulls([-40, 40, -7, 0], rows: 3) }

    func testAPullThatGoesOverIntoAScrollEndsWhereTheScrollEnds() throws {
        try withList(rows: 300) { stage, scroll, place in
            pull(stage, scroll, by: -40)
            for offset in [10, 300, 25] as [CGFloat] {
                stage.view.layerScrollMotion.place(scroll, offset)
                stage.show()
                let row = try XCTUnwrap(stage.view.rustPage?.firstVisibleRow())
                let above = (0 ..< row.index).reduce(CGFloat(0)) { $0 + CGFloat(30 + $1 % 7 * 5) }
                XCTAssertEqual(row.place, above - offset, accuracy: 0.01, "\(offset)")
            }
        }
    }
}
#endif
