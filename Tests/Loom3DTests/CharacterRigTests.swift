import XCTest
import AppKit
import Metal
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class CharacterRigTests: Loom3DTestCase {
    override func setUp() {
        super.setUp()
        DemoRig3D.register(named: "rig.glb")
    }

    func view(_ body: String, states: String = "") throws -> (LoomView, LoomScenePlugin) {
        let (v, p) = try loadScene("""
        \(states)
        Scene3D(camera: .perspective(fov: 40, position: [0, 2, 6], target: [0, 1, 0]), shadows: false) {
        \(body)
        }.frame(width: 400, height: 300)
        """)
        p.scene.update()
        return (v, p)
    }

    func forward(_ p: LoomScenePlugin, _ name: String, node: String = "hero") throws -> F3 {
        let n = try XCTUnwrap(p.scene.node(node))
        n.ensurePoseEvaluated()
        let m = try XCTUnwrap(n.jointWorldMatrix(named: name))
        return simd_normalize(F3(m.columns.2.x, m.columns.2.y, m.columns.2.z))
    }

    func testResumingAStoppedClipContinuesWhereItPaused() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle").stop(paused).id("hero")
        """, states: "state paused = false")
        for _ in 0 ..< 30 { p.tick(1 / 60) }
        let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
        let played = player.time
        XCTAssertGreaterThan(played, 0.2)
        for paused in [true, false] {
            v.runtime.set("paused", .bool(paused))
            v.updateNow()
            p.scene.update()
            XCTAssertEqual(player.playing, !paused)
            XCTAssertEqual(player.time, played, accuracy: 1e-5)
        }
    }

    func testLocomotionGoesIdleFacesMotionAndFiresFootsteps() throws {
        let (v, p) = try view("""
            Model("rig.glb").position([x, 0, 0]).play("idle").locomotion(walk: "walk", idle: "idle", face: true).footIK(["foot_L", "foot_R"]).id("hero")
            Mesh(.box).size([40, 0.2, 40]).position([0, -0.1, 0])
        """, states: """
        state x = 0.0
        state steps = 0
        on animationEvent(name, id, foot) { if name == "footstep" { steps += 1 } }
        """)
        var x = 0.0
        for _ in 0 ..< 150 {
            x += 1.2 / 60
            v.runtime.set("x", .double(x))
            v.updateNow()
            p.tick(1 / 60)
        }
        let n = try XCTUnwrap(p.scene.node("hero"))
        XCTAssertEqual(n.animPlayer?.clipName, "walk")
        let f = try forward(p, "head")
        XCTAssertGreaterThan(f.x, 0.85, "face: true turns the body towards +x, where it walks")
        XCTAssertGreaterThanOrEqual(Int(v.runtime.value(of: "steps")?.asDouble ?? 0), 3, "footsteps reach the document")
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        XCTAssertEqual(n.animPlayer?.clipName, "idle", "standing still goes back to idle")
    }

    func testChangingThePlaySpeedKeepsTheClipRunning() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle", speed: pace).id("hero")
        """, states: "state pace = 1.0")
        for _ in 0 ..< 30 { p.tick(1 / 60) }
        let player = try XCTUnwrap(p.scene.node("hero")?.animPlayer)
        let played = player.time
        XCTAssertGreaterThan(played, 0.2)
        v.runtime.set("pace", .double(2))
        v.updateNow()
        p.scene.update()
        XCTAssertEqual(player.speed, 2)
        XCTAssertEqual(player.time, played, accuracy: 1e-5, "a new speed does not rewind the clip")
    }

    func testAdditiveLayerAddsMotionOnTopOfAnyClip() throws {
        let (v, p) = try view("""
            Model("rig.glb").play("idle").speed(0).mix("breathe", weight: w, additive: true).id("hero")
        """, states: "state w = 0.0")
        let base = try forward(p, "head")
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        XCTAssertEqual(try forward(p, "head"), base, "weight 0 adds nothing")
        v.runtime.set("w", .double(1))
        v.updateNow()
        for _ in 0 ..< 90 { p.tick(1 / 60) }
        let breathing = try forward(p, "head")
        XCTAssertGreaterThan(simd_length(breathing - base), 0.01, "the breathe clip bends the spine and head on top of idle")
        XCTAssertEqual(p.scene.node("hero")?.animPlayer?.clipName, "idle")
    }

    static func stripSource(rig: String, ascii: String) -> String {
        """
        state x = -2.6
        state ballX = 1.5
        on tick(dt) {
            x = x + dt * 1.2
            if x > 2.6 { x = -2.6 }
            ballX = 1.5 * cos(x)
        }
        Scene3D(camera: .perspective(fov: 32, position: [1.2, 2.0, 6.2], target: [0, 0.75, 0]), background: "#1d2330", shadows: true) {
            Light(.ambient, intensity: 0.55)
            Light(.directional, intensity: 1.15, direction: [-0.4, -1, -0.6])
            Mesh(.box).size([12, 0.2, 6]).position([0, -0.1, 0]).color("#5d7a4e").ascii(.grass)
            for i in range(4) key i {
                Mesh(.box).size([0.7, 0.1 + i * 0.07, 1.4]).position([i * 1.15 - 1.5, (0.1 + i * 0.07) / 2, 0]).color("#9a8a70")
            }
            Mesh(.sphere).size(0.22).position([ballX, 1.9, 1.8]).material(.unlit("#f0c84a")).id("ball").ascii(.glow)
            Model("rig.glb").position([x, 0, 0]).rotation([0, 90, 0]).play("idle")\(rig).ascii(.hero).id("hero")
        }\(ascii).frame(width: 420, height: 300)
        """
    }

    func testRenderRigStrips() throws {
        guard let directory = ProcessInfo.processInfo.environment["LOOM_RIG_SHOTS"] else { throw XCTSkip("set LOOM_RIG_SHOTS=<folder> to write strips") }
        let full = ".locomotion(walk: \"walk\", run: \"jog\", idle: \"idle\", speeds: [1.2, 2.8]).footIK([\"foot_L\", \"foot_R\"]).lookAt(target: \"ball\", joints: [\"head\", \"neck\", \"spine_3\"]).springBones([\"scarf_1\", \"scarf_2\", \"scarf_3\", \"scarf_4\", \"scarf_5\"], wind: [1.5, 0, 0.6]).mix(\"breathe\", additive: true)"
        let plain = ".play(\"walk\")"
        let variants: [(String, String, String)] = [
            ("rig-off", plain, ""),
            ("rig-on", full, ""),
            ("rig-on-ascii", full, ".ascii(cell: [5, 9], quiet: 0.6, outline: 0.8, groundDim: 0.4)"),
        ]
        for (name, rig, ascii) in variants {
            let doc = try LoomCompiler.compile(Self.stripSource(rig: rig, ascii: ascii))
            let size = CGSize(width: 420, height: 300)
            let view = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: .app)
            view.startSources()
            view.updateNow()
            let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
            guard let renderer = plugin.renderer else { throw XCTSkip("Metal is unavailable") }
            let width = Int(size.width * 2), height = Int(size.height * 2)
            let frames = 6
            var strip = [UInt8](repeating: 0, count: width * frames * height * 4)
            for f in 0 ..< frames {
                for _ in 0 ..< (f == 0 ? 30 : 22) {
                    plugin.tick(1 / 60)
                    view.updateNow()
                }
                let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
                descriptor.usage = [.renderTarget, .shaderRead]
                descriptor.storageMode = .shared
                let texture = try XCTUnwrap(renderer.metal.device.makeTexture(descriptor: descriptor))
                plugin.render(dt: 0, snapshot: texture)
                var pixels = [UInt8](repeating: 0, count: width * height * 4)
                texture.getBytes(&pixels, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
                for y in 0 ..< height {
                    let from = y * width * 4, to = (y * width * frames + f * width) * 4
                    strip.replaceSubrange(to ..< to + width * 4, with: pixels[from ..< from + width * 4])
                }
            }
            Ascii3DTests.writePNG(strip, width: width * frames, height: height, to: URL(fileURLWithPath: directory).appendingPathComponent("\(name).png"))
        }
    }
}
