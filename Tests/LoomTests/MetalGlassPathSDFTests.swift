import Foundation
import LoomCore
import XCTest

final class MetalGlassPathSDFTests: XCTestCase {
    func testContentOffscreenIsTheGlassAtA23PixelInsetRoundedUpTo64() {
        XCTAssertEqual(MetalGlassForeground.contentOffscreen(glassPixels: [200, 150, 400, 300]), [177, 127, 448, 384])
        XCTAssertEqual(MetalGlassForeground.contentOffscreen(glassPixels: [0, 0, 240, 200]), [-23, -23, 320, 256])
        XCTAssertEqual(MetalGlassForeground.contentOffscreen(glassPixels: [0, 0, 600, 120]), [-23, -23, 704, 192])
        let f = MetalGlassForeground.contentLensing
        XCTAssertEqual(f.refractionAmount, -16)
        XCTAssertEqual(f.aberrationAmount, -5)
        XCTAssertEqual(f.aberrationAngle, Double.pi / 2)
    }
}
