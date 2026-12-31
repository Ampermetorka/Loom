import Foundation
import LoomCore
import LoomGeometry
import XCTest

final class EffectPlansTests: XCTestCase {
    func testGradientPlanOrdersUnsortedStopsAndNormalizesConicAngles() {
        let sorted = LoomGradientPlan.orderedStops(stops: [0.8, 0.2, 0.5, 0.2], colors: ["a", "b", "c", "d"])
        XCTAssertEqual(sorted.stops, [0.2, 0.2, 0.5, 0.8])
        XCTAssertEqual(sorted.colors, ["b", "d", "c", "a"])

        let single = LoomGradientPlan.orderedStops(stops: [0.3], colors: ["only"])
        XCTAssertEqual(single.stops, [0, 1])
        XCTAssertEqual(single.colors, ["only", "only"])

        let invalidStops = LoomGradientPlan(["stops": .list([.double(0), .double(.nan)])], colorCount: 2)
        XCTAssertNil(invalidStops.locations)

        let overflowPoint = LoomGradientPlan.unitPoint(.list([.double(1e300), .double(0.5)]))
        XCTAssertNil(overflowPoint)

        let nanAngle = LoomGradientPlan(["type": .string("conic"), "startAngle": .double(.nan)], colorCount: 2)
        XCTAssertEqual(nanAngle.conicAngle, 0)
        XCTAssertEqual(nanAngle.endPoint.x, 1, accuracy: 1e-6)
        XCTAssertEqual(nanAngle.endPoint.y, 0.5, accuracy: 1e-6)

        let conicEnd = LoomGradientPlan(["type": .string("conic"), "center": .list([.double(0.5), .double(0.5)]), "end": .list([.double(0.5), .double(1)])], colorCount: 2)
        XCTAssertEqual(conicEnd.conicAngle, .pi / 2, accuracy: 1e-9)
    }

    func testUniformCornerRadius() {
        XCTAssertEqual(LoomCornerGeometry(topLeading: 0, topTrailing: 0, bottomLeading: 0, bottomTrailing: 0).uniform, 0)
        XCTAssertEqual(LoomCornerGeometry(topLeading: 8, topTrailing: 0, bottomLeading: 8, bottomTrailing: 0).uniform, 8)
        XCTAssertNil(LoomCornerGeometry(topLeading: 8, topTrailing: 4, bottomLeading: 0, bottomTrailing: 0).uniform)
    }

    func testPathPlacementAndMaskPlansHandleBoundsAndInvalidInputs() {
        let fitted = LoomPathPlacement.fit(CGRect(x: 10, y: 20, width: 40, height: 20), in: CGSize(width: 80, height: 80))
        XCTAssertEqual(fitted.a, 2, accuracy: 1e-6)
        XCTAssertEqual(fitted.d, 2, accuracy: 1e-6)
        XCTAssertEqual(fitted.tx, -20, accuracy: 1e-6)
        XCTAssertEqual(fitted.ty, -20, accuracy: 1e-6)
        XCTAssertEqual(LoomPathPlacement.fit(CGRect(x: 0, y: 0, width: 10, height: 10), in: .zero), .identity)
        XCTAssertEqual(LoomPathPlacement.fit(.zero, in: CGSize(width: 40, height: 40)), .identity)
        XCTAssertEqual(LoomPathPlacement.transform(boundingBox: CGRect(x: 0, y: 0, width: 10, height: 10), in: CGSize(width: 50, height: 50), contentMode: "original"), .identity)

        XCTAssertNil(LoomPathOutlineSpec(["outline": .double(.infinity)]))
        XCTAssertEqual(LoomPathOutlineSpec(["outline": .list([.double(4), .double(-1), .double(.infinity), .double(2)]), "cap": .string("square"), "join": .string("round")]),
                       LoomPathOutlineSpec(["outline": .list([.double(4), .double(2)]), "cap": .string("square"), "join": .string("round")]))
    }
}
