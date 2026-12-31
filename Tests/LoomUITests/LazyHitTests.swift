import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LazyHitTests: LoomUITestCase {
    func testAPointerEventAsksThePageOnceAboutItsPoint() throws {
        let view = try loomView(Self.fixture("lazy-list-hit-window"), width: 400, height: 300, encoded: true)
        keepWindow(view, deferred: true)
        view.updateNow()
        let scroll = try XCTUnwrap(view.firstScroll()), isTapped: (Element) -> Bool = { $0.style.onTap != nil }
        var found = 0
        for dy in [0, 517, 40000] as [CGFloat] {
            view.scroll(scroll, by: dy)
            view.updateNow()
            for y in stride(from: CGFloat(0.5), to: 300, by: 12.4) {
                for x in [12, 40, 350] as [CGFloat] {
                    for match in [isTapped, { $0.kind == .text }, { _ in true }, { $0.kind == .rect }] {
                        let p = CGPoint(x: x, y: y), outside = view.hit(view.runtime.root, p, match)
                        view.withPointerHits(at: p) {
                            for _ in 0..<2 {
                                let inside = view.hit(view.runtime.root, p, match)
                                XCTAssertTrue(inside?.0 === outside?.0 && inside?.1 == outside?.1, "\(p)")
                            }
                        }
                        found += outside == nil ? 0 : 1
                    }
                }
            }
        }
        XCTAssertGreaterThan(found, 100)
        func place(_ y: CGFloat) -> CGPoint? { view.hit(view.runtime.root, CGPoint(x: 50, y: y), isTapped)?.1 }
        let first = try XCTUnwrap(place(100)), other = place(200)
        view.withPointerHits(at: CGPoint(x: 50, y: 100)) {
            XCTAssertEqual(place(100), first)
            view.scroll(scroll, by: -5)
            view.updateNow()
            XCTAssertEqual(place(100), first)
            XCTAssertNotEqual(place(200), other)
        }
        XCTAssertNotEqual(place(100), first)
    }
}
