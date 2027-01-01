import LoomGeometry
import XCTest

final class AffineInverseScaleTests: XCTestCase {
    func testRoundTripWithLargeAndSmallDeterminants() {
        let place = LoomTransform(translationX: 3, y: -4)
        for scale in [CGFloat.greatestFiniteMagnitude.squareRoot() * 2, CGFloat.leastNormalMagnitude] {
            let transform = LoomTransform(a: scale, b: scale, c: -scale, d: scale, tx: scale, ty: -scale)
            let result = place.concatenating(transform).concatenating(transform.inverted())
            XCTAssertEqual(result.tx, place.tx, accuracy: 1e-6)
            XCTAssertEqual(result.ty, place.ty, accuracy: 1e-6)
        }
    }

    func testFiniteInverseTranslationWithOverflowingNumerators() {
        let offset = CGFloat.greatestFiniteMagnitude * 0.75
        let scaled = LoomTransform(a: 2, b: 0, c: 0, d: 2, tx: offset, ty: -offset)
        let turned = LoomTransform(a: 0, b: 2, c: -2, d: 0, tx: offset, ty: -offset)
        for (transform, x, y) in [(scaled, -offset / 2, offset / 2), (turned, offset / 2, offset / 2)] {
            let inverse = transform.inverted()
            XCTAssertEqual(inverse.tx, x)
            XCTAssertEqual(inverse.ty, y)
            let origin = transform.concatenating(inverse)
            XCTAssertEqual(CGPoint(x: origin.tx, y: origin.ty), .zero)
        }
    }

    func testUnrepresentableInverseTranslationKeepsItsInfinity() {
        let maxValue = CGFloat.greatestFiniteMagnitude
        let transform = LoomTransform(a: 0, b: 0.125, c: 2, d: 4, tx: maxValue * 0.75, ty: maxValue * 0.25)
        XCTAssertEqual(transform.inverted().tx, .infinity)
    }

    func testSingularMatrixStillReturnsItself() {
        let singular = LoomTransform(a: 2, b: 4, c: 1, d: 2, tx: 5, ty: 6)
        XCTAssertEqual(singular.inverted(), singular)
    }
}
