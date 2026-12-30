import XCTest
import LoomCore
@testable import LoomUI

final class PointerLockPolicyTests: XCTestCase {
    func testCapturedScrollDeliversAtOnePointAndFallsBackToSwipe() {
        let eventPoint = CGPoint(x: 20, y: 30)
        let cases: [(hasScrollHandlers: Bool, consumesScroll: Bool, expected: [String])] = [
            (true, true, ["scroll handlers", "scroll"]),
            (true, false, ["scroll handlers", "scroll", "swipe"]),
            (false, true, ["scroll handlers", "swipe"]),
        ]

        for lockedPoint in [CGPoint.zero, nil] {
            for scenario in cases {
                var calls: [String] = []
                func record(_ call: String, at point: CGPoint, returning result: Bool) -> Bool {
                    XCTAssertEqual(point, lockedPoint ?? eventPoint)
                    calls.append(call)
                    return result
                }
                func convertPoint() -> CGPoint {
                    calls.append("convert")
                    return eventPoint
                }
                func eventKind() -> LoomEventKind {
                    calls.append("event kind")
                    return .scroll
                }
                func hasScrollHandlers() -> Bool {
                    calls.append("scroll handlers")
                    return scenario.hasScrollHandlers
                }

                LoomPointerLockPolicy.deliverCapturedGesture(
                    kind: eventKind(),
                    lockedPoint: lockedPoint,
                    eventPoint: convertPoint(),
                    hasScrollHandlers: hasScrollHandlers(),
                    scroll: { record("scroll", at: $0, returning: scenario.consumesScroll) },
                    swipe: { record("swipe", at: $0, returning: false) },
                    magnify: { record("magnify", at: $0, returning: false) },
                    rotate: { record("rotate", at: $0, returning: false) }
                )

                let expected = (lockedPoint == nil ? ["convert"] : []) + ["event kind"] + scenario.expected
                XCTAssertEqual(calls, expected)
            }
        }
    }

}
