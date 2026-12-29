import XCTest
import LoomSIMD
@testable import Loom3D
import LoomCore

final class TerrainMeshTests: XCTestCase {
    func testTerrainVisibilityKeepsTheShadowMarginAndClipsOnlyColor() {
        let planes = M3D.frustumPlanes(M3D.identity)
        func visibility(_ x: Float, _ margin: Float) -> TerrainVisibility {
            TerrainVisibility(planes: planes, lo: F3(x, 0, 0), hi: F3(x + 0.5, 0.5, 0.5), margin: margin)
        }
        XCTAssertEqual(visibility(0, 2), .color)
        XCTAssertEqual(visibility(1, 2), .color)
        XCTAssertEqual(visibility(1.1, 0), .hidden)
        XCTAssertEqual(visibility(2.5, 2), .shadow)
        XCTAssertEqual(visibility(3.1, 2), .hidden)
    }

    func testInvalidTileDoesNotDropItsValidNeighbor() throws {
        for blocks in [false, true] {
            var grid = TerrainGrid(LoomRecord(["size": .list([.int(64), .int(32)]),
                "style": .string(blocks ? "blocks" : "smooth")]), trust: .app)
            let original = try XCTUnwrap(grid.samples?.heights)
            var malformed = original
            malformed[0] = 1025
            grid.useHeights(malformed)
            let heights = try XCTUnwrap(grid.samples?.heights)
            XCTAssertEqual(heights[0], 1025)
            XCTAssertNil(grid.surface(grid.originX, grid.originZ))
            XCTAssertNotNil(grid.surface(0, 0))
            func page(_ indices: [Int], heights: [Float]) -> [(index: Int, entry: MeshEntry)] {
                if blocks { return TerrainTile.entries(grid, indices, heights: heights) }
                return TerrainTile.smoothPage(grid, indices, heights: heights)
            }
            let expected = try XCTUnwrap(page([1], heights: original).first?.entry)
            for indices in [[0, 1], [1, 0]] {
                let tiles = page(indices, heights: heights)
                XCTAssertEqual(tiles.map { $0.index }, [1])
                let entry = try XCTUnwrap(tiles.first?.entry)
                XCTAssertEqual(entry.lo, expected.lo)
                XCTAssertEqual(entry.hi, expected.hi)
                XCTAssertEqual(entry.triangles, expected.triangles)
                XCTAssertEqual(entry.terrainPage?.terrainWords, expected.terrainPage?.terrainWords)
            }
        }
    }

    func testBridgeMeshRejectsInvalidBoundsWithValidGeometry() {
        let points: [[Float]] = [[0, 0, 0], [1, 0, 0], [0, 1, 0]]
        let vertices: [UInt32] = points.flatMap { $0.map(\.bitPattern) + [UInt32(0), UInt32.max] }
        let bounds: [Float] = [0, 0, 0, 1, 1, 0]
        func decode(_ bounds: [Float]) -> MeshData {
            let words: [UInt32] = [99, 3, 3] + bounds.map(\.bitPattern) + vertices + [0, 1, 2]
            return MeshData.bridgeMesh(words.dropFirst())
        }
        XCTAssertEqual(decode(bounds).indices, [0, 1, 2])
        for (index, value) in [(0, Float.nan), (0, -.infinity), (4, .infinity), (5, -1)] {
            var malformed = bounds
            malformed[index] = value
            let mesh = decode(malformed)
            XCTAssertTrue(mesh.vertices.isEmpty)
            XCTAssertTrue(mesh.indices.isEmpty)
        }
    }

    func testTrustAndNonFiniteRuntimeValues() {
        for trust in LoomTrust.allCases {
            let g = TerrainGrid(LoomRecord(["size": .list([.double(1e300), .int(-5)]), "cell": .double(.nan), "step": .double(-1),
                "height": .record(LoomRecord(["case": .string("noise"), "scale": .double(0), "octaves": .int(Int.max),
                                             "amplitude": .double(.infinity), "seed": .double(1e300)]))]), trust: trust)
            XCTAssertEqual(g.width, LoomTerrainLimits.cells(trust))
            XCTAssertEqual(g.depth, 1)
            XCTAssertEqual(g.cell, 1)
            XCTAssertEqual(g.step, 0.01)
            XCTAssertTrue(g.sample(g.width, 1).isFinite)
            XCTAssertNil(g.surface(.infinity, .nan))
        }
    }
}
