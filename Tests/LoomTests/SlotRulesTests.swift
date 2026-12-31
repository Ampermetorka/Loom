import LoomCoreAnimation
import LoomGeometry
import XCTest

final class SlotRulesTests: XCTestCase {
    private final class View {}

    func testHitsGoThroughTheRulesInOrder() {
        let slot = View(), child = View(), other = View(), point = CGPoint(x: 5, y: 5)
        func hit(ignored: Bool = false, takesHits: Bool = true, passesBackground: Bool = false, accepts: ((CGPoint) -> Bool)? = nil,
                 route: ((View, CGPoint) -> View?)? = nil, below: View?) -> View? {
            LoomSlotHit(ignored: ignored, takesHits: takesHits, passesBackground: passesBackground, accepts: accepts, route: route).target(in: slot, at: point) { _ in below }
        }
        XCTAssertNil(hit(ignored: true, accepts: { _ in true }, below: child))
        XCTAssertTrue(hit(takesHits: false, accepts: { $0 == point }, below: child) === slot)
        XCTAssertNil(hit(accepts: { _ in false }, below: child))
        XCTAssertNil(hit(takesHits: false, below: child))
        XCTAssertNil(hit(below: nil))
        XCTAssertTrue(hit(passesBackground: true, below: child) === child)
        XCTAssertNil(hit(passesBackground: true, below: slot))
        XCTAssertTrue(hit(below: slot) === slot)
        XCTAssertTrue(hit(passesBackground: true, route: { found, at in found === slot && at == point ? other : nil }, below: slot) === other)
        XCTAssertNil(hit(route: { _, _ in nil }, below: child))
    }

    func testASlotIsNotSearchedWhenItsRuleDecidesAlone() {
        let slot = View()
        var searches = 0
        let ignored = LoomSlotHit<View>(ignored: true, takesHits: true, passesBackground: false, accepts: nil, route: nil)
        let accepting = LoomSlotHit<View>(ignored: false, takesHits: true, passesBackground: false, accepts: { _ in true }, route: nil)
        for rule in [ignored, accepting] {
            _ = rule.target(in: slot, at: .zero) { _ in
                searches += 1
                return nil
            }
        }
        XCTAssertEqual(searches, 0)
    }

    func testASlotIsKeptWhileItIsInAWindow() {
        let surface = View(), old = View()
        XCTAssertTrue(LoomSlotMount.kept(inParent: true, surface, retained: true) === surface)
        XCTAssertNil(LoomSlotMount.kept(inParent: true, surface, retained: false))
        XCTAssertNil(LoomSlotMount.kept(inParent: false, surface, retained: true))
        XCTAssertNil(LoomSlotMount.kept(old, inWindow: false, surface, retained: true))
        XCTAssertTrue(LoomSlotMount.kept(old, inWindow: true, surface, retained: true) === surface)
        XCTAssertTrue(LoomSlotMount.kept(old, inWindow: true, surface, retained: false) === old)
    }

    func testAMirrorTurnsAroundTheMiddle() {
        let size = CGSize(width: 200, height: 80)
        XCTAssertTrue(LoomSlotMirror.none.transform(size: size, anchor: .zero).isIdentity)
        func place(_ x: CGFloat, _ y: CGFloat, _ mirror: LoomSlotMirror, anchor: CGPoint) -> CGPoint {
            let t = mirror.transform(size: size, anchor: anchor), left = x - size.width * anchor.x, top = y - size.height * anchor.y
            return CGPoint(x: left * t.m11 + t.m41 + size.width * anchor.x, y: top * t.m22 + t.m42 + size.height * anchor.y)
        }
        for anchor in [CGPoint.zero, CGPoint(x: 0.5, y: 0.5), CGPoint(x: 1, y: 0.25)] {
            XCTAssertEqual(place(0, 10, LoomSlotMirror(x: -1, y: 1), anchor: anchor), CGPoint(x: 200, y: 10))
            XCTAssertEqual(place(30, 10, LoomSlotMirror(x: 1, y: -1), anchor: anchor), CGPoint(x: 30, y: 70))
            XCTAssertEqual(place(100, 40, LoomSlotMirror(x: -1, y: -1), anchor: anchor), CGPoint(x: 100, y: 40))
        }
    }
}
