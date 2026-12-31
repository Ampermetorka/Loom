import LoomCore
@testable import LoomUI
import XCTest

final class GlassPlacementFrameTests: XCTestCase {
    func testPlacementFrameOriginAndAdjustedInitialFrame() {
        let model = LoomGlassPlacementFrame(
            position: CGPoint(x: 50, y: 40),
            bounds: CGRect(x: 0, y: 0, width: 100, height: 60),
            anchor: CGPoint(x: 0.5, y: 0.5)
        )
        XCTAssertEqual(model.origin, CGPoint(x: 0, y: 10))
        XCTAssertEqual(model.unrotatedFrame, CGRect(x: 0, y: 10, width: 100, height: 60))

        let sampled = LoomGlassPlacementFrame(
            position: CGPoint(x: 60, y: 45),
            bounds: CGRect(x: 4, y: 6, width: 120, height: 80),
            anchor: CGPoint(x: 0.5, y: 0.5)
        )
        let memberAdjusted = LoomGlassPlacementFrame.adjustedInitialFrame(
            CGRect(x: 10, y: 20, width: 100, height: 60),
            sampled: sampled,
            model: model,
            isMember: true
        )
        XCTAssertEqual(memberAdjusted, CGRect(x: 10, y: 15, width: 120, height: 80))

        let ancestorAdjusted = LoomGlassPlacementFrame.adjustedInitialFrame(
            CGRect(x: 10, y: 20, width: 100, height: 60),
            sampled: sampled,
            model: model,
            isMember: false
        )
        XCTAssertEqual(ancestorAdjusted, CGRect(x: 6, y: 9, width: 100, height: 60))
    }

    func testGlassMetricsAndPortableKeys() {
        let small = LoomGlassMetrics.metrics(CGSize(width: 40, height: 80))
        XCTAssertEqual(small.bleed, 14, accuracy: 1e-6)
        XCTAssertEqual(small.refraction, -20, accuracy: 1e-6)
        XCTAssertEqual(small.refractionHeight, 10, accuracy: 1e-6)

        let large = LoomGlassMetrics.metrics(CGSize(width: 300, height: 200))
        XCTAssertEqual(large.bleed, 70, accuracy: 1e-6)
        XCTAssertEqual(large.refraction, -60, accuracy: 1e-6)
        XCTAssertEqual(large.refractionHeight, 20, accuracy: 1e-6)

        let a = LoomGlassKey(dark: true, tint: [1, 0, 0, 0.5])
        let b = LoomGlassKey(dark: true, tint: [1, 0, 0, 0.5], shaped: true)
        XCTAssertNotEqual(a, b)
    }
}
