import Foundation
import LoomCore
import XCTest

final class MetalGlassControlsTests: XCTestCase {
    func testPressReplaysEveryDragWhenTheFrameGridArrives() {
        var grid = MetalGlassSegmentedLens.FrameGrid(origin: 0, period: 0.01)
        for k in 1...12 { grid.noteFrame(target: Double(k) / 100, timestamp: Double(k - 1) / 100) }
        func trace(grid: MetalGlassSegmentedLens.FrameGrid?) -> MetalGlassPress {
            var press = MetalGlassPress(width: 128, height: 36)
            press.frameGrid = grid
            press.press(at: .zero, time: 0)
            for k in 1...4100 {
                press.drag(to: CGPoint(x: Double(k % 60), y: 7), time: Double(k) / 100000)
            }
            press.endPress(at: press.pointer, time: 0.045)
            return press
        }
        let waiting = trace(grid: nil), expected = trace(grid: grid)
        var replay = waiting
        replay.follow(grid)
        XCTAssertNotEqual(waiting.scale.startTime, replay.scale.startTime)
        XCTAssertEqual(replay.scale, expected.scale)
        for k in 0...120 { XCTAssertEqual(replay.state(at: Double(k) / 300), expected.state(at: Double(k) / 300)) }
        XCTAssertNil(waiting.frameGrid)
    }

    func testLongPressDropsOnlyItsOwnCopyAndSkipsTheNextLift() {
        var held = MetalGlassPress(width: 230, height: 36)
        held.releaseCutoff = MetalGlassPress.releaseCutoff(width: 230)
        held.press(at: .zero, time: 0)
        var copy = held
        copy.endPress(at: .zero, time: 0.41)
        XCTAssertTrue(held.pressed)
        XCTAssertTrue(copy.droppedOnRelease)
        XCTAssertTrue(copy.nextPressUnanimated)
        copy.press(at: .zero, time: 0.42)
        XCTAssertFalse(copy.nextPressUnanimated)
        XCTAssertEqual(copy.scale.value(at: 0.42), held.pressedScale)
        XCTAssertFalse(held.droppedOnRelease)
    }

    func testPressInteractionKeepsItsTimingAndReleaseState() {
        var p = MetalGlassPress(width: 200, height: 60)
        p.press(at: CGPoint(x: 100, y: 30), time: 1)
        XCTAssertEqual(p.state(at: 1.001).scale, 1)
        XCTAssertGreaterThan(p.state(at: 1.2).scale, 1.005)
        XCTAssertGreaterThan(p.state(at: 1.2).glowOpacity, 0)
        p.endPress(at: CGPoint(x: 100, y: 30), time: 1.3)
        XCTAssertFalse(p.state(at: 4).active)
    }

    func testControlScenesRemainAvailable() {
        XCTAssertNotNil(MetalGlassControlScenes.lens(frame: CGRect(x: 0, y: 0, width: 60, height: 44), canvas: [60, 44], scale: 2)?.foreground)
    }
}
