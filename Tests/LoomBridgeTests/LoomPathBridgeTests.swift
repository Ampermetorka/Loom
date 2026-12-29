import CLoomBridge
import Dispatch
import LoomBridge
@testable import LoomGame
import XCTest

final class LoomPathBridgeTests: XCTestCase {
    private func grid(_ side: Float = 32) throws -> LoomNavGrid {
        try XCTUnwrap(LoomNavGrid(originX: 0, originZ: 0, sizeX: side, sizeZ: side, cell: 0.5))
    }

    func testRoutesOfOneTwoAndManyPointsAreWhole() throws {
        let grid = try grid()
        XCTAssertEqual(grid.path(from: [2, 2], to: [2, 2], radius: 0.4), LoomNavPath(points: [[2, 2]], reached: true))
        XCTAssertEqual(grid.path(from: [2, 2], to: [40, 2], radius: 0.4), LoomNavPath(points: [[2, 2], [32, 2]], reached: false))
        let walls = (0..<7).compactMap { LoomNavShape(boxX: $0 % 2 == 0 ? 14 : 18, z: Float($0) * 4 + 4, width: 28, depth: 0.5) }
        grid.update(blocked: walls, open: [])
        for _ in 0..<2 {
            let far = try XCTUnwrap(grid.path(from: [2, 2], to: [2, 30], radius: 0.4))
            XCTAssertGreaterThan(far.points.count, 14)
            XCTAssertEqual([far.points.first, far.points.last], [[2, 2], [2, 30]])
            XCTAssertEqual(Set(far.points).count, far.points.count)
            XCTAssertEqual(grid.path(from: [2, 2], to: [5, 2.5], radius: 0.4)?.points, [[2, 2], [5, 2.5]])
        }
    }

    func testAGridIsFreedWithItsSwiftObject() throws {
        weak var gone: LoomNavGrid?
        for _ in 0..<200 {
            let grid = try XCTUnwrap(LoomNavGrid(originX: 0, originZ: 0, sizeX: 1000, sizeZ: 1000, cell: 1))
            XCTAssertEqual(grid.update(blocked: [], open: []), 1_000_000)
            gone = grid
        }
        XCTAssertNil(gone)
        let last = loom_nav_grid_new(LoomNavFrame(origin_x: 0, origin_z: 0, size_x: 1, size_z: 1, cell: 1, max_cells: 1, shape_cells: 1, columns: 0, rows: 0, state: 0))
        XCTAssertTrue(loom_bridge_free(last.id))
        for id in last.id - 200 ..< last.id { XCTAssertEqual(loom_nav_grid_frame(id).state, LOOM_BRIDGE_FAILED) }
    }

    func testGridsOfManyThreadsStayApart() throws {
        let grids = try (0..<8).map { _ in try grid() }
        let expected = try (0..<8).map { index in try route(grid(), index) }
        DispatchQueue.concurrentPerform(iterations: 8) { index in
            for _ in 0..<20 { XCTAssertEqual(try? route(grids[index], index), expected[index]) }
        }
    }

    private func route(_ grid: LoomNavGrid, _ index: Int) throws -> LoomNavPath {
        let wall = try XCTUnwrap(LoomNavShape(boxX: 16, z: Float(index) + 4, width: 1, depth: 30))
        grid.update(blocked: [wall], open: [])
        return try XCTUnwrap(grid.path(from: [2, 4], to: [30, 4], radius: 0.4))
    }
}
