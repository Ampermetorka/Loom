import LoomCore
import XCTest
@testable import LoomUI

final class EffectBudgetTests: XCTestCase {
    func testDerivedFrameAndStepBudgets() {
        let game = LoomEffectBudget.pluginGame
        XCTAssertEqual(game.continuous, .plugin)
        XCTAssertEqual(game.bodies, LoomContinuousBudget.plugin.bodies)
        XCTAssertEqual(LoomContinuousBudget.plugin.bodies, 320)
    }

    func testThePageGetsEveryLimitOfASurface() {
        let slow = LoomEffectBudget.unoptimizedSlowdown
        XCTAssertEqual(LoomEffectBudget.plugin.physicsLimits,
                       [.int(300), .int(100), .int(300), .int(4), .double(2), .double(60), .double(4 * slow), .int(8), .int(4), .double(120),
                        .int(64), .int(256), .double(60), .double(60), .int(2), .double(40 * slow), .int(3), .double(60), .int(64), .int(65_536), .int(64), .bool(false)])
        XCTAssertEqual(LoomEffectBudget.pluginGame.physicsLimits,
                       [.int(320), .int(100), .int(300), .int(4), .double(2), .double(60), .double(4 * slow), .int(8), .int(4), .double(120),
                        .int(64), .int(256), .double(60), .double(60), .int(2), .double(40 * slow), .int(3), .double(60), .int(64), .int(65_536), .int(64), .bool(true)])
    }

    func testUserActionGateCreditsAndRefresh() {
        var gate = LoomUserActionGate(runsPerAction: 2)
        XCTAssertTrue(gate.take(1))
        XCTAssertTrue(gate.take(1))
        XCTAssertFalse(gate.take(1))
        XCTAssertEqual(gate.granted, 2)
        XCTAssertEqual(gate.refused, 1)

        XCTAssertTrue(gate.take(2))
        XCTAssertEqual(gate.credits, 1)
        XCTAssertEqual(gate.granted, 3)
    }
}
