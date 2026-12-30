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
}
