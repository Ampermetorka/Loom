import LoomGeometry
import XCTest

final class PortableGeometryTests: XCTestCase {
    func testAffineCompositionAndBounds() {
        let transform = CGAffineTransform(scaleX: -2, y: 3).concatenating(CGAffineTransform(translationX: 4, y: 5))
        let point = CGPoint(x: 3, y: 2)
        XCTAssertEqual(point.applying(transform), CGPoint(x: -2, y: 11))
        XCTAssertEqual(point.applying(transform).applying(transform.inverted()).y, point.y, accuracy: 0.00001)
        let size = CGSize(width: 5, height: 4)
        XCTAssertEqual(size.applying(transform), CGSize(width: -10, height: 12))
        let rect = CGRect(origin: point, size: size)
        XCTAssertEqual(rect.applying(transform), CGRect(x: -12, y: 11, width: 10, height: 12))
        XCTAssertTrue(CGRect.null.applying(transform).isNull)
        let rotated = rect.applying(CGAffineTransform(rotationAngle: .pi / 2))
        XCTAssertEqual(rotated.minX, -6, accuracy: 0.00001)
        XCTAssertEqual(rotated.maxY, 8, accuracy: 0.00001)
        XCTAssertEqual(LoomTransform3D(affine: transform).m41, 4)
    }
}
