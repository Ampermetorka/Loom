import CLoomMacDisplay
import LoomCompiler
import LoomCore
import LoomCoreAnimationCA
import XCTest
@testable import LoomUI

final class CheckboxLayerTests: XCTestCase {
    private func picture(_ side: Int) throws -> CGImage {
        try XCTUnwrap(LoomRaster.image(in: CGRect(x: 0, y: 0, width: side, height: side), scale: 1) { context in
            context.setFillColor(CGColor(gray: 0, alpha: 1))
            context.fill(CGRect(x: 0, y: 0, width: side, height: side))
        })
    }

    func testAnUncheckedBoxKeepsItsMarkSmallAroundAWholePixel() throws {
        for (side, on) in [(25, false), (24, false), (24, true)] {
            let box = try picture(40), tick = try picture(side)
            var theme = LoomTheme.light
            theme.images = { $0 == "box" ? box : $0 == "tick" ? tick : nil }
            let view = try rendered("VStack { Image(\"box\").checkmark(\"tick\").selected(\(on)).frame(width: 20, height: 20) }", width: 100, height: 100, theme: theme)
            let root = try XCTUnwrap(view.rustPage?.shownContent)
            let layer = try XCTUnwrap(sequence(first: root) { $0.sublayers?.first }.first { LoomMacKeptPaint($0) is CALayer })
            let mark = try XCTUnwrap(LoomMacKeptPaint(layer) as? CALayer)
            XCTAssertEqual(mark.opacity, on ? 1 : 0)
            XCTAssertNotNil(layer.contents)
            XCTAssertNotNil(mark.contents)
            XCTAssertEqual(mark.bounds, CGRect(x: 0, y: 0, width: 20, height: 20))
            XCTAssertEqual(mark.position, CGPoint(x: 10, y: 10))
            XCTAssertNil(mark.animationKeys())
            let pixel = (CGFloat(side / 2) - CGFloat(side) / 2) / mark.contentsScale
            let small = CATransform3DScale(CATransform3DMakeTranslation(pixel * 0.8, pixel * 0.8, 0), 0.2, 0.2, 1)
            for (now, then) in zip([mark.transform.m11, mark.transform.m22, mark.transform.m41, mark.transform.m42], on ? [1, 1, 0, 0] : [small.m11, small.m22, small.m41, small.m42]) {
                XCTAssertEqual(now, then, accuracy: 1e-9)
            }
        }
    }

    func testABoxWithoutAFrameGetsAPictureOfTwentyPoints() {
        XCTAssertEqual(LoomCheckboxControl.imageSize(.zero), CGSize(width: 20, height: 20))
        XCTAssertEqual(LoomCheckboxControl.imageSize(CGSize(width: 14, height: 0)), CGSize(width: 14, height: 0))
    }
}
