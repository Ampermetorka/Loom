import AppKit
import LoomCompiler
import LoomCore
import LoomDeformables
import LoomTools
import LoomUI
import simd
import XCTest
@testable import Loom3D

final class DeformablePhysics3DTests: Headless3DTestCase {
    private func makeView(_ source: String) throws -> LoomView {
        let view = try loomView(source, width: 440, height: 460)
        view.updateNow()
        return view
    }

    func testGalleryMeshDeformsAndRaycastSupportsDragging() throws {
        let page = try XCTUnwrap(GalleryFixtures.page("physics-soft-cloth-3d"))
        let view = try makeView(page.source)
        let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
        let physics = try XCTUnwrap(plugin.physics)
        XCTAssertEqual(physics.deformables.count, 3)
        let model = try XCTUnwrap(physics.deformables.first { $0.node.id == "bubble" })
        let center = model.body.center
        let before = model.body.positions
        let start = center + F3(0, 0, 5)
        XCTAssertTrue(physics.beginGrab(origin: start, direction: F3(0, 0, -1)))
        physics.moveGrab(origin: start + F3(0.25, 0.4, 0), direction: F3(0, 0, -1))
        for _ in 0..<30 { plugin.tick(1 / 60) }
        XCTAssertNotEqual(model.body.positions, before)
        XCTAssertGreaterThan(model.mesh.triangles, 0)
        XCTAssertGreaterThan(model.body.measure / model.body.restMeasure, 0.5)
        physics.endGrab()
        var times: [Double] = []
        for i in 0..<240 {
            if i % 45 == 0 { physics.wakeAll(); plugin.physicsAwake = true }
            plugin.tick(1 / 60)
            if i >= 20 { times.append(plugin.stats.lastFrameMs) }
        }
        times.sort()
        print("physics2-bench \(page.id) median=\(times[times.count / 2]) ms p95=\(times[209]) ms")
        XCTAssertFalse(plugin.stats.paused)
    }

    func testSensorExitContactImpulseAndBreak() throws {
        let view = try makeView("""
        state entered = false
        state exited = false
        state broke = false
        state impact = 0
        on physicsSensorEnter3d(a, b) { if a == "gate" && b == "ball" { entered = true } }
        on physicsSensorExit3d(a, b) { if a == "gate" && b == "ball" { exited = true } }
        on physicsBreak3d(a, kind, value) { if a == "ball" { broke = true } }
        on physicsContactImpulse3d(a, b, value) { impact = value }
        Scene3D(gravity: [0, -10, 0], shadows: false) {
            Mesh(.box).size([5, 0.3, 5]).position([0, -0.15, 0]).body3d(.static).id("floor")
            Mesh(.box).size([3, 0.2, 3]).position([0, 1.5, 0]).visible(false).body3d(.sensor).id("gate")
            Mesh(.sphere).size(0.6).position([0, 3, 0]).body3d(.breakable, breakImpulse: 0.01).id("ball")
        }.frame(width: 400, height: 320)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
        for _ in 0..<180 { plugin.tick(1 / 60) }
        XCTAssertEqual(view.runtime.value(of: "entered"), .bool(true))
        XCTAssertEqual(view.runtime.value(of: "exited"), .bool(true))
        XCTAssertEqual(view.runtime.value(of: "broke"), .bool(true))
        XCTAssertGreaterThan(view.runtime.value(of: "impact")?.asDouble ?? 0, 0)
        XCTAssertEqual(plugin.physics?.world.bodyCount, 2)
        XCTAssertEqual(plugin.query("g3d.regionQuery", [.int(-2), .int(-1), .int(-2), .int(2), .int(3), .int(2)]),
                       .list([.string("floor"), .string("gate")]))
    }

    func testDeformableCrossesInvisibleSensor() throws {
        let view = try makeView("""
        state events = []
        on physicsSensorEnter3d(sensor, other) { events = events + [sensor + ":" + other] }
        on physicsSensorExit3d(sensor, other) { events = events + ["left:" + other] }
        Scene3D(gravity: [0, 0, 0]) {
            Mesh(.box).size([1.5, 1.5, 1.5]).visible(false).body3d(.sensor).id("gate")
            Mesh(.sphere).size(0.8).position([-2, 0, 0]).body3d(.soft).id("bubble")
        }.frame(width: 400, height: 320)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
        plugin.perform("g3d.place", [.string("bubble"), .int(0), .int(0), .int(0)])
        for _ in 0..<4 { plugin.tick(1 / 60) }
        plugin.perform("g3d.place", [.string("bubble"), .int(2), .int(0), .int(0)])
        for _ in 0..<4 { plugin.tick(1 / 60) }
        XCTAssertEqual(view.runtime.value(of: "events"), .list([.string("gate:bubble"), .string("left:bubble")]))
    }
}
