import AppKit
import simd
import XCTest
@testable import Loom3D
import LoomCompiler
import LoomCore
import LoomUI

final class SwayTests: Loom3DTestCase {
    func scene(_ nodes: String, states: String = "") throws -> (LoomView, LoomScenePlugin) {
        let view = try loomView("""
        \(states)
        Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10], target: [0, 0, 0]), background: "#000", shadows: false) {
        \(nodes)
        }.frame(width: 300, height: 200)
        """, width: 300, height: 200)
        view.startSources()
        view.updateNow()
        return (view, try XCTUnwrap(view.plugin(LoomScenePlugin.self)))
    }

    func testOffscreenWindNodesWaitAndGrassPushersReachTheShader() throws {
        let (_, p) = try scene("""
            Mesh(.box).size([0.2, 1, 0.2]).position([0, 0.5, -400]).sway().id("far")
            Mesh(.box).size(0.4).position([1, 0.2, 0]).id("hero")
            GlyphGrass(area: [6, 6], density: 4, push: ["hero"], pushRadius: 1.3)
        """)
        for _ in 0..<30 { p.tick(1 / 60) }
        XCTAssertEqual(try XCTUnwrap(p.scene.node("far")).sway.tilt, .zero, "nodes outside the view aren't simulated")
        XCTAssertEqual(p.uniforms.pushers[0], 1, accuracy: 1e-4)
        XCTAssertEqual(p.uniforms.pushers[3], 1.3, accuracy: 1e-4)
    }
}
