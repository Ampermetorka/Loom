import XCTest
@testable import LoomUI
import LoomGeometry

final class IconRasterPolicyTests: XCTestCase {
    func testPixelSizeBoundsAndRounding() {
        let rounded = LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10.2, height: 5.1), scale: 2)
        XCTAssertEqual(rounded?.width, 21)
        XCTAssertEqual(rounded?.height, 11)
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 0, height: 10), scale: 2))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10, height: 10), scale: 0))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 10, height: 10), scale: 9))
        XCTAssertNil(LoomIconRasterPolicy.pixelSize(size: CGSize(width: 2049, height: 10), scale: 2))
    }

    func testDensityFollowsTheStrongerAxisOfTheDevice() {
        let icon = CGSize(width: 10, height: 8), natural = CGRect(origin: .zero, size: icon)
        func density(_ a: CGFloat, _ b: CGFloat, _ c: CGFloat, _ d: CGFloat, in rect: CGRect? = nil, size: CGSize? = nil) -> CGFloat {
            LoomIconRasterPolicy.density(CGAffineTransform(a: a, b: b, c: c, d: d, tx: 40, ty: -7), drawing: size ?? icon, in: rect ?? natural)
        }
        XCTAssertEqual(density(1, 0, 0, 1), 1)
        XCTAssertEqual(density(2, 0, 0, -2), 2)
        XCTAssertEqual(density(1, 0, 0, 3), 3)
        XCTAssertEqual(density(0, 2, -2, 0), 2, "a quarter turn keeps the density")
        XCTAssertEqual(density(3, 4, 0, 1), 5)
        XCTAssertEqual(density(1, 0, 0, 1, in: CGRect(x: 5, y: 5, width: 10, height: 24)), 3, "a stretched icon needs its longer side")
        XCTAssertEqual(density(2, 0, 0, 2, in: CGRect(x: 0, y: 0, width: 5, height: 4)), 1)
        XCTAssertEqual(density(2, 0, 0, 2, in: .zero), 2)
        XCTAssertEqual(density(2, 0, 0, 2, size: CGSize(width: 0, height: 8)), 2)
    }

    func testOnlyTheScalesTheDeviceNeedsAreDrawn() {
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: nil), 1...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 1), 1...1)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 0.5), 1...1)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 1.01), 2...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: 3), 2...2)
        XCTAssertEqual(LoomIconRasterPolicy.scales(density: .nan), 1...1)
    }
}
