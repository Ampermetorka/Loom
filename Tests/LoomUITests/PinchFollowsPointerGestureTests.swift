import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class PinchFollowsPointerGestureTests: LoomUITestCase {
    private func makeView(handler: String = ".onDrag { drags += 1 }") throws -> LoomView {
        return shown(try loomView("""
        state scale = 1.0
        state angle = 0.0
        state ends = 0
        state otherScale = 1.0
        state drags = 0
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 80, height: 60).margin(leading: 20, top: 50)
                .onMagnify { scale = scale * (1.0 + magnification); if ended { ends += 1 } }
                .onRotate { angle = angle + degrees; if ended { ends += 1 } }
                \(handler)
                .id("sticker")
            Rect().frame(width: 120, height: 60).margin(leading: 200, top: 50)
                .onMagnify { otherScale = otherScale * (1.0 + magnification) }
                .id("other")
        }
        """, width: 400, height: 300, encoded: true))
    }

    private func double(_ view: LoomView, _ name: String) -> Double { view.runtime.value(of: name)?.asDouble ?? -1 }

    func testWithoutAnActiveGestureThePinchHitTestsAsBefore() throws {
        let view = try makeView()
        XCTAssertTrue(view.gestureMagnify(at: CGPoint(x: 250, y: 80), phase: .began, magnification: 1))
        XCTAssertEqual(double(view, "otherScale"), 2, accuracy: 0.0001)
        XCTAssertEqual(double(view, "scale"), 1, accuracy: 0.0001)
        XCTAssertNil(view.gestures.pinchMonitor)
    }
}
