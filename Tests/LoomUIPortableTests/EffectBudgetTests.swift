import XCTest
@testable import LoomUI

final class EffectBudgetTests: XCTestCase {
    func testDerivedFrameAndStepBudgets() {
        let plugin = LoomEffectBudget.plugin
        XCTAssertEqual(plugin.runFrames, 122)
        XCTAssertEqual(plugin.runSteps, 240)
        XCTAssertEqual(plugin.runMilliseconds, 480, accuracy: 1e-9)

        let game = LoomEffectBudget.pluginGame
        XCTAssertEqual(game.continuous, .plugin)
        XCTAssertEqual(game.bodies, LoomContinuousBudget.plugin.bodies)
        XCTAssertEqual(LoomContinuousBudget.plugin.bodies, 320)
    }

    func testThePageGetsEveryLimitOfASurface() {
        let effect = LoomEffectBudget.plugin.physicsLimits, game = LoomEffectBudget.pluginGame.physicsLimits
        XCTAssertEqual([effect.bodies, effect.joints, effect.particles, effect.containers, effect.slowFrames, effect.steps], [300, 100, 300, 4, 8, 4])
        XCTAssertEqual([effect.seconds, effect.fps, effect.hz, effect.milliseconds], [2, 60, 120, 4 * LoomEffectBudget.unoptimizedSlowdown])
        XCTAssertEqual([game.bodies, game.moving, game.fixed, game.gameSteps, game.overSeconds, game.sprites, game.pixels, game.frames], [320, 64, 256, 2, 3, 64, 65_536, 64])
        XCTAssertEqual([game.gameFPS, game.gameHz, game.idle, game.cpu], [60, 60, 60, 40 * LoomEffectBudget.unoptimizedSlowdown])
        XCTAssertFalse(effect.games)
        XCTAssertTrue(game.games)
    }

    func testUserActionGateCreditsAndRefresh() {
        var gate = LoomUserActionGate(runsPerAction: 2)
        XCTAssertTrue(gate.isFresh(1))
        XCTAssertTrue(gate.take(1))
        XCTAssertFalse(gate.isFresh(1))
        XCTAssertTrue(gate.take(1))
        XCTAssertFalse(gate.take(1))
        XCTAssertEqual(gate.granted, 2)
        XCTAssertEqual(gate.refused, 1)

        XCTAssertTrue(gate.isFresh(2))
        XCTAssertTrue(gate.take(2))
        XCTAssertEqual(gate.credits, 1)
        XCTAssertEqual(gate.granted, 3)
    }
}
