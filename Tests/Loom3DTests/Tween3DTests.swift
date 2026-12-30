import XCTest
import AppKit
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class Tween3DTests: Loom3DTestCase {
    override func setUp() {
        super.setUp()
        DemoRig3D.register(named: "rig.glb")
    }

    func view(_ source: String) throws -> (LoomView, LoomScenePlugin) { try loadScene(source, size: CGSize(width: 300, height: 200)) }

    static let legs = """
    state leg = 0
    state legStart = 0.0
    state clock = 0.0
    state late = 0.0
    on tick(dt) {
        clock += dt
        if clock - legStart >= 0.5 + late {
            legStart += 0.5
            leg += 1
        }
    }
    """

    func testLocomotionMeasuresTheShownTweenSpeed() throws {
        let (_, p) = try view("""
        \(Self.legs)
        Scene3D(camera: .ortho(size: 8)) {
            Model("rig.glb").position([leg, 0, 0]).rotation([0, 90, 0]).animation(duration: 0.5, curve: "linear").play("idle").locomotion(walk: "walk", idle: "idle", speeds: [1.2, 2.8]).id("hero")
        }.frame(height: 200)
        """)
        var speeds: [Float] = []
        for frame in 0 ..< 160 {
            p.tick(1 / 16)
            if frame > 64, let speed = p.scene.node("hero")?.rig?.speed { speeds.append(speed) }
        }
        XCTAssertGreaterThan(speeds.count, 80)
        for speed in speeds { XCTAssertEqual(speed, 2, accuracy: 2e-3, "a linear tween reads as an exact 2 m/s") }
        XCTAssertEqual(p.scene.node("hero")?.animPlayer?.clipName, "walk")
    }
}
