import XCTest
import LoomCoreAnimation
import LoomGeometry

final class FollowedMotionTests: XCTestCase {
    private let beside = LoomFollowGeometry(scaleX: 1, scaleY: 1, pivot: CGPoint(x: 30, y: -20))
    private let flipped = LoomFollowGeometry(scaleX: 1, scaleY: -1, pivot: CGPoint(x: 30, y: -20))

    private func apply(_ t: LoomTransform3D, to point: CGPoint) -> CGPoint {
        CGPoint(x: point.x * t.m11 + point.y * t.m21 + t.m41, y: point.x * t.m12 + point.y * t.m22 + t.m42)
    }

    private func assertPoint(_ point: CGPoint, _ x: CGFloat, _ y: CGFloat, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(point.x, x, accuracy: 1e-9, file: file, line: line)
        XCTAssertEqual(point.y, y, accuracy: 1e-9, file: file, line: line)
    }

    func testTheSpaceBetweenTwoLayersIsReadFromFourConvertedPoints() {
        let geometry = LoomFollowGeometry(origin: CGPoint(x: 10, y: 200), unitX: CGPoint(x: 12, y: 200), unitY: CGPoint(x: 10, y: 199),
                                          source: CGPoint(x: 60, y: 150), follower: CGPoint(x: 45, y: 170))
        XCTAssertEqual(geometry, LoomFollowGeometry(scaleX: 2, scaleY: -1, pivot: CGPoint(x: 15, y: -20)))
    }

    func testAScaledSourceMovesItsFollowerTowardsTheSharedCentre() {
        let half = beside.scaled(x: 0.5, y: 0.5)
        assertPoint(apply(half, to: beside.pivot), 30, -20)
        assertPoint(apply(half, to: .zero), 15, -10)
        assertPoint(apply(half, to: CGPoint(x: 40, y: 0)), 35, -10)
        assertPoint(apply(beside.scaled(x: 2, y: 1), to: CGPoint(x: 40, y: 10)), 50, 10)
    }

    func testATurnOfTheSourceSwingsItsFollowerAroundTheSourceCentre() {
        let quarter = beside.turned(by: .pi / 2)
        assertPoint(apply(quarter, to: beside.pivot), 30, -20)
        assertPoint(apply(quarter, to: .zero), 10, -50)
        assertPoint(apply(quarter, to: CGPoint(x: 1, y: 0)), 10, -49)
        XCTAssertTrue(beside.turned(by: 0).isIdentity)
    }

    func testATurnRunsTheOtherWayInASpaceThatIsFlippedOnOneAxis() {
        assertPoint(apply(flipped.turned(by: .pi / 2), to: .zero), 50, 10)
        XCTAssertEqual(flipped.turned(by: 0.3), beside.turned(by: -0.3))
        let both = LoomFollowGeometry(scaleX: -1, scaleY: -1, pivot: beside.pivot)
        XCTAssertEqual(both.turned(by: 0.3), beside.turned(by: 0.3))
    }

    func testAMoveInsideAMatrixIsScaledIntoTheSpaceOfTheFollower() {
        let geometry = LoomFollowGeometry(scaleX: 2, scaleY: -1, pivot: CGPoint(x: 30, y: -20))
        let moved = geometry.relative(LoomTransform3D.identity.translatedBy(x: 5, y: 7, z: 0))
        XCTAssertEqual(moved, LoomTransform3D.identity.translatedBy(x: 10, y: -7, z: 0))
        let shrunk = LoomTransform3D(affine: LoomTransform(a: 0.5, b: 0, c: 0, d: 0.5, tx: 0, ty: 20))
        assertPoint(apply(geometry.relative(shrunk), to: .zero), 15, -30)
    }
}
