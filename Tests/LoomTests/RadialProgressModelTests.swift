import LoomGeometry
import XCTest
@testable import LoomCore

final class RadialProgressModelTests: XCTestCase {
    func testGlyphNamesMatchTheHostStates() {
        XCTAssertEqual(RadialGlyph("download", icon: ""), .remote)
        XCTAssertEqual(RadialGlyph("cancel", icon: ""), .fetching)
        XCTAssertEqual(RadialGlyph("done", icon: ""), .success)
        XCTAssertEqual(RadialGlyph("icon", icon: "pause"), .icon("pause"))
        XCTAssertEqual(RadialGlyph("unknown", icon: "pause"), .none)
    }

    private func fetching(_ progress: CGFloat = 0.4) -> RadialProgressModel {
        var model = RadialProgressModel()
        model.set(RadialState(glyph: .fetching, progress: progress, force: false), animated: false, at: 0, reduceMotion: false)
        return model
    }

    func testTheRingSpinsUntilTheFrameThatHidesIt() throws {
        var model = fetching()
        let endless = try XCTUnwrap(RadialSpin(model.frames(from: 0)))
        XCTAssertEqual(endless.begin, 0)
        XCTAssertEqual(endless.duration, .infinity)
        XCTAssertEqual(RadialSpin.turn, 2)
        model.set(RadialState(glyph: .play, progress: 0, force: false), animated: true, at: 1, reduceMotion: false)
        let last = try XCTUnwrap(RadialSpin(model.frames(from: 1)))
        XCTAssertEqual(last.begin, 0)
        XCTAssertEqual(last.duration, try XCTUnwrap(model.ring.alphaTrack).end, accuracy: 1e-9)
        model.advance(to: 3)
        XCTAssertNil(RadialSpin(model.frames(from: 3)))
        XCTAssertNil(RadialSpin([]))
    }

    func testAFlowSpinsFromTheAngleWhereTheArrowEntersTheRing() throws {
        var model = RadialProgressModel()
        model.set(RadialState(glyph: .remote, progress: 0, force: false), animated: false, at: 0, reduceMotion: false)
        model.set(RadialState(glyph: .fetching, progress: 0.4, force: false), animated: true, at: 1, reduceMotion: false)
        let spin = try XCTUnwrap(RadialSpin(model.frames(from: 1)))
        XCTAssertEqual(spin.begin, try XCTUnwrap(model.flowTrack).end)
        XCTAssertEqual(spin.from, model.flowPath().entryAngle + .pi / 2, accuracy: 1e-9)
        XCTAssertEqual(spin.duration, .infinity)
    }
}
