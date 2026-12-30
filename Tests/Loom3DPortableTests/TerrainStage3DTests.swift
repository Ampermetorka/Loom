@testable import Loom3D
import LoomCore
import LoomSIMD
import XCTest

final class TerrainStage3DTests: XCTestCase {
    func testSceneAdmissionAtLowerRuntimeTrust() throws {
        let stage = try SceneStage(nodes: """
            Terrain(size: [256, 256]).id("first")
            Terrain(size: [32, 32]).id("second")
            """, trust: .untrusted)
        let grid = try XCTUnwrap(stage.scene.terrainNode("first")?.terrain?.grid)
        XCTAssertEqual(grid.width, 128)
        XCTAssertEqual(grid.depth, 128)
        XCTAssertNil(stage.scene.terrainNode("second"))
        XCTAssertEqual(stage.scene.terrains.count, 1)
    }

    func testShadowDamageCoversPreviousAndCurrentCasterBounds() throws {
        let stage = try SceneStage(nodes: "Mesh(.box).id(\"a\")\nMesh(.box).id(\"b\")")
        let scene = stage.scene
        scene.rebuildBatches()
        let a = try XCTUnwrap(scene.node("a")), b = try XCTUnwrap(scene.node("b"))
        let cache = TerrainShadows()
        let light = M3D.identity
        a.lo = F3(-0.6, 0.2, -1)
        a.hi = F3(-0.5, 0.3, 1)
        b.lo = F3(-0.4, 0.1, -1)
        b.hi = F3(-0.3, 0.2, 1)
        let old = TerrainShadowRect.projected(a.lo, a.hi, light: light, size: 100)
        XCTAssertLessThanOrEqual(old.lo.x, 19)
        XCTAssertGreaterThanOrEqual(old.hi.y, 41)
        XCTAssertNil(cache.update(main: [a, b], fringe: [], light: light, size: 100, scene: scene))
        XCTAssertEqual(cache.update(main: [a, b], fringe: [], light: light, size: 100, scene: scene), TerrainShadowRect())
        a.instance.columns.3.x += 0.4
        a.lo.x += 0.4
        a.hi.x += 0.4
        var expected = old
        expected.include(.projected(a.lo, a.hi, light: light, size: 100))
        XCTAssertEqual(cache.update(main: [a, b], fringe: [], light: light, size: 100, scene: scene), expected)
        XCTAssertTrue(scene.batches[b.batch].shadowDirty)
        b.castShadow = false
        XCTAssertEqual(cache.update(main: [a], fringe: [b], light: light, size: 100, scene: scene),
                       TerrainShadowRect.projected(b.lo, b.hi, light: light, size: 100))
        XCTAssertNil(cache.update(main: [a], fringe: [], light: light, size: 128, scene: scene))
        cache.invalidate()
        XCTAssertNil(cache.update(main: [a], fringe: [], light: light, size: 128, scene: scene))
        let outside = TerrainShadowRect.projected(F3(2, 3, 0), F3(4, 5, 1), light: light, size: 100)
        XCTAssertTrue(outside.empty)
    }

    func testContinuousBrushDoesNotStarveAnotherTerrain() throws {
        let stage = try SceneStage(nodes: """
            Terrain(size: [64, 64]).id("a")
            Terrain(size: [64, 64]).id("b")
            """)
        let b = try XCTUnwrap(stage.scene.node("b")?.terrain)
        let old = try XCTUnwrap(b.chunks.first?.mesh)
        try stage.sculpt("b", x: 0, z: 0, radius: 3, by: 1)
        let deadline = Date().addingTimeInterval(5)
        while b.chunks.first?.mesh === old && Date() < deadline {
            try stage.sculpt("a", x: 0, z: 0, radius: 3, by: 0.02)
            stage.step(1 / 120)
            Thread.sleep(forTimeInterval: 0.001)
        }
        XCTAssertFalse(b.chunks.first?.mesh === old)
        stage.finishMeshing()
    }
}
