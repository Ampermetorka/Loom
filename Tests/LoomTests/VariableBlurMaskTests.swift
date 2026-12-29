import Foundation
import LoomGeometry
import XCTest

final class VariableBlurMaskTests: XCTestCase {
    func testGradientStopsRemainNormalizedOrderedAndComplete() {
        let stops = LoomVariableBlurMask.gradientStops
        XCTAssertEqual(stops.count, 90)
        XCTAssertEqual(stops.first?.location, 0)
        XCTAssertEqual(stops.last?.location, 1)
        XCTAssertEqual(stops.first?.alpha, 1)
        XCTAssertEqual(stops.last?.alpha, 0)
        XCTAssertTrue(zip(stops, stops.dropFirst()).allSatisfy { $0.0.location < $0.1.location && $0.0.alpha >= $0.1.alpha })
        XCTAssertEqual(stops[38].location, 0.32752613240418116, accuracy: 1e-12)
        XCTAssertEqual(stops[38].alpha, 0.6862745098039216 / 0.8470588235294118, accuracy: 1e-12)
    }

    func testBottomAndTopMasksMirrorWithFractionalScale() {
        let size = CGSize(width: 30, height: 75)
        let bottom = LoomVariableBlurMask.layout(size: size, height: 50, edgeSize: 13, fade: .bottom)
        let top = LoomVariableBlurMask.layout(size: size, height: 50, edgeSize: 13, fade: .top)
        XCTAssertEqual(bottom.gradientFrame, CGRect(x: 0, y: 55.5, width: 30, height: 19.5))
        XCTAssertEqual(bottom.solidFrame, CGRect(x: 0, y: 0, width: 30, height: 55.5))
        XCTAssertEqual(bottom.gradientStart, CGPoint(x: 0, y: 55.5))
        XCTAssertEqual(bottom.gradientEnd, CGPoint(x: 0, y: 75))
        XCTAssertEqual(top.gradientFrame, CGRect(x: 0, y: 0, width: 30, height: 19.5))
        XCTAssertEqual(top.solidFrame, CGRect(x: 0, y: 19.5, width: 30, height: 55.5))
        XCTAssertEqual(top.gradientStart, CGPoint(x: 0, y: 19.5))
        XCTAssertEqual(top.gradientEnd, CGPoint.zero)
    }

    func testEdgeAndMaskHeightClamp() {
        let size = CGSize(width: 10, height: 20)
        for fade in [LoomVariableBlurMask.Fade.bottom, .top] {
            let zero = LoomVariableBlurMask.layout(size: size, height: 0, edgeSize: -2, fade: fade)
            XCTAssertEqual(zero.gradientFrame.height, 0)
            XCTAssertEqual(zero.solidFrame, CGRect(origin: .zero, size: size))
            let full = LoomVariableBlurMask.layout(size: size, height: 0, edgeSize: 10, fade: fade)
            XCTAssertEqual(full.gradientFrame, CGRect(origin: .zero, size: size))
            XCTAssertEqual(full.solidFrame.height, 0)
        }
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: -5), 1)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 33.5), 33.5)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 5000), 2048)
        XCTAssertEqual(LoomVariableBlurMask.captureDensity, 1.5)
    }
}
