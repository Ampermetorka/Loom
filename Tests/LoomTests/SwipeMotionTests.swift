@testable import LoomCore
import XCTest

final class SwipeMotionTests: XCTestCase {
    func testRefusedLayoutDoesNotPlaceButtonsOrPlayIcons() {
        let button = LoomSwipeLayout.Button(titleSize: CGSize(width: 30, height: 13), icon: .init(size: CGSize(width: 64, height: 32)))
        let buttons = [button, button]
        let metrics = LoomSwipeMetrics.fitting(height: 70, buttons: buttons, pills: false, titleLineHeight: 14)
        let base = LoomSwipeLayout(metrics: metrics, buttons: buttons, direction: -1, size: CGSize(width: 400, height: 70), scale: 2)
        var motion = LoomSwipeMotion()
        motion.configure(base.parameters(isDestructive: false))
        motion.begin()
        motion.change(translation: 104, velocity: 0, distanceFromCommitEdge: .greatestFiniteMagnitude)
        for scale: CGFloat in [0, -1, .nan, .infinity] {
            let invalid = LoomSwipeLayout(metrics: base.metrics, buttons: base.buttons, direction: base.direction, size: base.size, scale: scale)
            let frame = invalid.frame(motion)
            XCTAssertEqual(frame.strip, .zero)
            XCTAssertEqual(frame.offset, 0)
            XCTAssertTrue(frame.buttons.allSatisfy { $0.slot == .zero && $0.opacity == 0 })
            XCTAssertFalse(motion.playsIcon(0, in: invalid, playing: true))
        }
    }
}
