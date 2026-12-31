import LoomCore
import XCTest

final class KeyframeMaskPlanTests: XCTestCase {
    private let layer = CGRect(x: 0, y: 0, width: 100, height: 60)

    private func keyframes(_ values: [String: [Double]]) -> LoomKeyframes {
        LoomKeyframes(values: values, duration: 1, repeatCount: 0, autoreverse: false, delay: 0, timing: .named("linear"))
    }

    func testTheMaskRestsWhereItsLastFrameLeavesIt() throws {
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(keyframes(["maskWidth": [10, 40], "maskX": [-30, 5], "maskRadius": [0, 8]]), bounds: layer))
        XCTAssertEqual(plan.bounds, CGRect(x: 0, y: 0, width: 40, height: 60))
        XCTAssertEqual(plan.position, CGPoint(x: 55, y: 30))
        XCTAssertEqual(plan.radius, 8)
        XCTAssertEqual(plan.ring, 0)
        XCTAssertEqual(plan.tracks.map(\.name), ["maskWidth", "maskRadius", "maskX"])
        XCTAssertEqual(plan.tracks.map(\.path), ["bounds.size.width", "cornerRadius", "position.x"])
        XCTAssertEqual(plan.tracks.map(\.additive), [false, false, true])
        XCTAssertEqual(plan.tracks[2].values, [-35, 0])
    }

    func testAFlippedParentTurnsOnlyTheVerticalShift() throws {
        let k = keyframes(["maskX": [0, 4], "maskY": [0, 10]])
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer, ySign: -1))
        XCTAssertEqual(plan.position, CGPoint(x: 54, y: 20))
        XCTAssertEqual(plan.tracks.map(\.values), [[-4, 0], [10, 0]])
    }

    func testNegativeSizesCollapseInsteadOfTurningInsideOut() throws {
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(keyframes(["maskWidth": [20, -5], "maskRadius": [-3, -1]]), bounds: layer))
        XCTAssertEqual(plan.bounds.width, 0)
        XCTAssertEqual(plan.radius, 0)
        XCTAssertEqual(plan.tracks.map(\.values), [[20, 0], [0, 0]])
    }

    func testAnInvertedMaskGrowsARingThatCoversTheLayerAtItsFurthestShift() throws {
        var k = keyframes(["maskWidth": [10, 40], "maskRadius": [2, 8], "maskX": [-30, 0]])
        k.maskInverted = true
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer))
        XCTAssertTrue(plan.inverted)
        XCTAssertEqual(plan.ring, 220)
        XCTAssertEqual(plan.bounds.size, CGSize(width: 480, height: 500))
        XCTAssertEqual(plan.radius, 228)
        XCTAssertEqual(plan.tracks.map(\.values), [[450, 480], [222, 228], [-30, 0]])
    }

    func testTheCornerShapeFollowsTheMaskBeforeTheLayer() throws {
        var k = keyframes(["maskWidth": [1, 2]])
        func curves() throws -> [Bool] {
            let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer))
            let resting = [false, true].map { plan.shown(smooth: $0).isContinuous }
            XCTAssertEqual([false, true].map { plan.isContinuous(on: $0) }, resting)
            XCTAssertEqual([false, true].map { plan.shown(at: 0.5, smooth: $0).isContinuous }, resting)
            return resting
        }
        XCTAssertEqual(try curves(), [false, true])
        k.maskCircular = true
        XCTAssertEqual(try curves(), [false, false])
        k.maskContinuous = true
        XCTAssertEqual(try curves(), [true, true])
    }

    func testAMomentShowsTheMaskInTheMiddleOfTheView() throws {
        var k = keyframes(["maskWidth": [-10, 40], "maskHeight": [10, 30], "maskX": [-8, 4], "maskY": [2, 10], "maskRadius": [1, 23]])
        k.maskInverted = true
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer)), half = plan.shown(at: 0.5)
        XCTAssertEqual(half, LoomKeyframeMask(rect: CGRect(x: 38, y: 26, width: 20, height: 20), radius: 12, inverted: true))
        XCTAssertEqual(half.radius, 10)
        XCTAssertEqual(plan.shown(), LoomKeyframeMask(rect: CGRect(x: 34, y: 25, width: 40, height: 30), radius: 15, inverted: true))
        XCTAssertEqual(plan.shown(at: 0.5, in: CGRect(x: 0, y: 0, width: 200, height: 60)).rect, CGRect(x: 88, y: 26, width: 20, height: 20))
        XCTAssertEqual(LoomKeyframeMaskPlan(k, bounds: layer, ySign: -1)?.shown(at: 0.5).rect.midY, 24)
        XCTAssertNil(LoomKeyframeMaskPlan(keyframes(["opacity": [0, 1]]), bounds: layer))
    }

    func testAMaskFarLargerThanTheViewKeepsItsSizeAndPlace() throws {
        let k = keyframes(["maskWidth": [2_000_000, 2_000_000], "maskX": [750_000, 750_000]])
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer)), rect = CGRect(x: -249_950, y: 0, width: 2_000_000, height: 60)
        XCTAssertEqual(plan.bounds.width, 2_000_000)
        XCTAssertEqual(plan.position, CGPoint(x: 750_050, y: 30))
        XCTAssertEqual(plan.tracks.map(\.values), [[2_000_000, 2_000_000], [0, 0]])
        XCTAssertEqual(plan.shown(at: 0.5).rect, rect)
        XCTAssertEqual(plan.shown().rect, rect)
    }

    func testValuesThatAreNotNumbersStayInTheView() throws {
        let k = keyframes(["maskWidth": [.nan, .infinity], "maskX": [-.infinity, 1e300], "maskHeight": []])
        let plan = try XCTUnwrap(LoomKeyframeMaskPlan(k, bounds: layer))
        XCTAssertEqual(plan.shown(), LoomKeyframeMask(rect: CGRect(x: 1e300, y: 0, width: 0, height: 60)))
        XCTAssertEqual(plan.tracks.map(\.name), ["maskWidth", "maskX"])
    }
}
