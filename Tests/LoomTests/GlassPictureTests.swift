import XCTest
@testable import LoomCore

final class GlassPictureTests: XCTestCase {
    private func press(glow: Double = 0, big: Double = 0, size: Double = 96, center: CGPoint = .zero) -> MetalGlassPress.State {
        MetalGlassPress.State(scale: 1.25, glowCenter: center, glowSize: size, glowOpacity: glow, bigGlowOpacity: big, active: true)
    }

    private func picture(_ press: MetalGlassPress.State? = nil) -> [Double] { (press ?? self.press()).pictureNumbers }

    func testAGlowTooWeakToSeeLeavesThePictureAlone() {
        XCTAssertEqual(picture(press(glow: 1e-4, big: 1e-4)), picture())
        XCTAssertEqual(picture(press(glow: 1e-5, size: 90, center: CGPoint(x: 4, y: 5))), picture())
        XCTAssertNotEqual(picture(press(big: 0.5)), picture())
        let glowing = picture(press(glow: 0.5))
        XCTAssertNotEqual(glowing, picture())
        XCTAssertNotEqual(glowing, picture(press(glow: 0.5, size: 90)))
        XCTAssertNotEqual(glowing, picture(press(glow: 0.5, center: CGPoint(x: 4, y: 0))))
        XCTAssertNotEqual(glowing, picture(press(glow: 0.5, center: CGPoint(x: 0, y: 4))))
        var bar = press(glow: 0.5)
        bar.glowBaseSize = 40
        XCTAssertNotEqual(glowing, picture(bar))
        for state in [press(glow: 0.5), press(big: 0.5)] {
            var limited = state
            limited.glowLimit = 1
            XCTAssertNotEqual(picture(state), picture(limited))
        }
        var quiet = press()
        quiet.glowLimit = 1
        XCTAssertEqual(picture(quiet), picture())
    }
}
