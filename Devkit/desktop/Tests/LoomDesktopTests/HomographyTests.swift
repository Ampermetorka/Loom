@testable import LoomRenderer
import LoomGeometry
import XCTest

final class HomographyTests: XCTestCase {
    private func turn(_ degrees: Double, x: CGFloat = 0, y: CGFloat = 1, z: CGFloat = 0, eye: Double, about: CGPoint = .zero) -> Homography {
        var m = LoomTransform3D.identity
        m.m34 = CGFloat(-1 / eye)
        let spin = Homography(m.rotatedBy(angle: CGFloat(degrees * .pi / 180), x: x, y: y, z: z))
        let (dx, dy) = (Double(about.x), Double(about.y))
        return Homography(.translation(-dx, -dy)).then(spin).then(Homography(.translation(dx, dy)))
    }

    private var some: [Homography] {
        [turn(50, eye: 300, about: CGPoint(x: 80, y: 50)), turn(-35, x: 1, y: 0.4, z: 0.2, eye: 500), turn(130, eye: 300, about: CGPoint(x: 80, y: 50)),
         turn(20, x: 1, y: 0, eye: 200, about: CGPoint(x: 0, y: 100)).then(Homography(Affine(a: -2, b: 0.3, c: 0.1, d: 1.5, tx: 40, ty: -30))), Homography(Affine(a: 0.6, b: 0.8, c: -0.8, d: 0.6, tx: 7, ty: 9))]
    }

    func testNestedTurnsLandWhereCoreAnimationPutsThem() throws {
        let inner = turn(-50, eye: 300, about: CGPoint(x: 45, y: 25)), outer = turn(50, eye: 300, about: CGPoint(x: 80, y: 50))
        let whole = inner.then(Homography(.translation(30, 20))).then(outer).then(Homography(.translation(50, 50)))
        for (x, y, shown) in [(5.0, 5.0, (110.37072578476574, 75.0485638951108)), (80, 40, (142.05966607984485, 110.92254817324302)), (45, 25, (126.74449762652122, 94.93533738917846))] {
            let place = try XCTUnwrap(whole.apply(x, y)), back = try XCTUnwrap(whole.back(shown.0, shown.1))
            XCTAssertEqual(place.x, shown.0, accuracy: 1e-9)
            XCTAssertEqual(place.y, shown.1, accuracy: 1e-9)
            XCTAssertEqual(back.x, x, accuracy: 1e-9)
            XCTAssertEqual(back.y, y, accuracy: 1e-9)
        }
    }

    func testAnAffinePlaceStaysTheSame() throws {
        let flat = Affine(a: 0.5, b: 0.2, c: -0.1, d: 2, tx: 3, ty: 4), whole = Homography(flat)
        var doubled = whole
        (doubled.a, doubled.b, doubled.c, doubled.d, doubled.tx, doubled.ty, doubled.r) = (1, 0.4, -0.2, 4, 6, 8, 2)
        for place in [whole, doubled] {
            let shown = try XCTUnwrap(place.apply(10, 20))
            XCTAssertEqual(shown.x, flat.apply(10, 20).x)
            XCTAssertEqual(shown.y, flat.apply(10, 20).y)
        }
    }

    func testTheInverseBringsEveryPointBack() throws {
        for place in some {
            for (x, y) in [(0.0, 0.0), (160, 0), (31, 77), (160, 100)] {
                let shown = try XCTUnwrap(place.apply(x, y)), back = try XCTUnwrap(place.back(shown.x, shown.y))
                XCTAssertEqual(back.x, x, accuracy: 1e-7)
                XCTAssertEqual(back.y, y, accuracy: 1e-7)
            }
        }
        XCTAssertNil(turn(90, eye: 300).inverse)
        XCTAssertNil(Homography(.scale(0, 1)).inverse)
        XCTAssertNotNil(Homography(.scale(1e-4, 1e-4)).inverse)
        XCTAssertNotNil(turn(89.9, eye: 300).inverse)
    }

    func testAPointBehindTheEyeHasNoPlace() throws {
        let close = turn(70, eye: 60, about: CGPoint(x: 80, y: 50))
        XCTAssertNil(close.apply(0, 50))
        XCTAssertNotNil(close.apply(120, 50))
        let horizon = try XCTUnwrap(close.apply(160, 50)), beyond = (x: horizon.x + 400, y: 50.0)
        XCTAssertNil(close.back(beyond.x, beyond.y))
    }
}
