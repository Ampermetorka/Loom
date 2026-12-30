import Foundation
@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomSIMD
import XCTest

final class PortableMaterial3DTests: XCTestCase {
    private static func material(_ body: String, _ nodes: String, camera: String = ".ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])") -> String {
        """
        shader made \"\"\"
        LOOM_MATERIAL(made) {
        \(body)
        }
        \"\"\"
        Scene3D(camera: \(camera), background: "#000000") {
            \(nodes)
        }.frame(width: 100, height: 100)
        """
    }

    private static let square = "[\"positions\": [-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], \"indices\": [0, 1, 2, 0, 2, 3]]"

    private func draw(_ trust: LoomTrust, _ source: String) throws -> SceneDriver3D {
        let document = try LoomCompiler.compile(source, trust: trust)
        let runtime = LoomTestPage(document: document, trust: trust)
        let scene = try runtime.scene3D(100)
        let driver = SceneDriver3D(trust: trust, materials: SceneDriver3D.materials(in: document))
        driver.sync(scene)
        XCTAssertTrue(driver.draw(width: 100, height: 100))
        return driver
    }

    private func pixel(_ driver: SceneDriver3D, _ x: Int, _ y: Int) -> SIMD4<UInt8> { driver.pixel(x, y) }

    private final class Blocks {
        private let nodes = (0 ..< 60).map { _ in NSObject() }
        private let materials = RasterMaterials3D()

        func settled(_ works: [(pixels: Double, triangles: Double)]) -> [RasterMaterial3D] {
            var made = zip(nodes, works).map { node, work in
                RasterMaterial3D(node: ObjectIdentifier(node), slot: 0, arguments: [], model: (.zero, .zero, .zero), eye: .zero, localEye: .zero, light: .zero, viewport: .zero,
                                 time: 0, scale: 1, cost: 1, plain: RasterSurface3D(material: 1, roughness: 0, metalness: 0),
                                 blocks: SIMD8((0 ..< 8).map { min(work.pixels, work.pixels / Double(1 << (2 * $0)) + work.triangles) }))
            }
            materials.settle(&made)
            return made
        }

        func steps(_ works: [(pixels: Double, triangles: Double)]) -> [Int] { settled(works).map(\.step) }
        func plain(_ works: [(pixels: Double, triangles: Double)]) -> [Bool] { settled(works).map(\.isPlain) }
    }

    func testTheMostCostlyNodesGetTheLargestBlocks() {
        let limit = RasterMaterials3D.work
        XCTAssertEqual(Blocks().steps([]), [])
        XCTAssertEqual(Blocks().steps([(limit / 2, 0), (limit / 2, 0)]), [1, 1])
        XCTAssertEqual(Blocks().steps([(limit * 3, 0), (limit / 100, 0), (0, 0)]), [2, 1, 1])
        XCTAssertEqual(Blocks().steps(Array(repeating: (limit / 40, 0), count: 60)), Array(repeating: 2, count: 60))
        XCTAssertEqual(Blocks().steps([(limit * 240, 0), (limit / 100, 0)]), [16, 1])
        XCTAssertEqual(Blocks().steps([(limit * 9, limit * 0.9), (0, 0)]), [16, 1])
        XCTAssertEqual(Blocks().plain([(limit * 9, limit * 0.9), (limit / 100, limit / 200)]), [false, false])
        XCTAssertEqual(Blocks().plain([(limit * 9, limit * 0.6), (limit * 9, limit * 0.7), (limit / 100, limit / 200)]), [false, true, false])
        XCTAssertEqual(Blocks().plain([(.infinity, 0), (.nan, 0), (limit / 100, 0)]), [true, true, false])
    }

    func testTheWorkOfAllNodesTogetherStaysInTheLimit() {
        let limit = RasterMaterials3D.work
        func total(_ works: [(pixels: Double, triangles: Double)]) -> Double { Blocks().settled(works).reduce(0) { $1.isPlain ? $0 : $0 + $1.work } }
        XCTAssertLessThanOrEqual(total([(limit * 9, limit * 0.9), (limit * 0.9, 0)]), limit * 1.000001)
        var state: UInt64 = 11
        func random() -> Double {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double(state >> 40) / Double(1 << 24)
        }
        for scene in 0 ..< 3000 {
            let works = (0 ..< 1 + scene % 60).map { _ in (pixels: limit * exp2(random() * 16 - 12), triangles: limit * exp2(random() * 14 - 14)) }
            XCTAssertLessThanOrEqual(total(works), limit * 1.000001, "\(scene)")
        }
    }

    func testANodeThatDrawsAsLambertDoesNotComeAndGo() {
        let limit = RasterMaterials3D.work, blocks = Blocks()
        var last: [Bool] = []
        for frame in 0 ..< 60 {
            let shown = blocks.plain((0 ..< 20).map { (limit * 9, limit * 0.055 * (1 + 0.05 * sin(Double(frame + $0)))) })
            XCTAssertTrue(shown.contains(true) && shown.contains(false))
            XCTAssertFalse(zip(last, shown).contains { $0 && !$1 }, "\(frame)")
            last = shown
        }
        XCTAssertEqual(blocks.plain((0 ..< 20).map { _ in (limit * 0.5, limit * 0.03) }), Array(repeating: false, count: 20))
    }

    func testBlocksDoNotFlickerWhenTheWorkSwaysOrANodeLeaves() {
        let limit = RasterMaterials3D.work
        for level in stride(from: 0.01, through: 0.4, by: 0.005) {
            let blocks = Blocks()
            var last: [Int] = []
            for frame in 0 ..< 60 {
                let sway = 1 + 0.05 * sin(Double(frame)), shown = blocks.steps((0 ..< (frame % 2 == 0 ? 20 : 19)).map { (limit * level * sway * (1 + Double($0) / 40), 0) })
                XCTAssertFalse(zip(shown, last).contains { $0 < $1 }, "\(level) \(frame)")
                last = shown
            }
        }
        let blocks = Blocks()
        XCTAssertEqual(blocks.steps([(limit * 1.1, 0)]), [2])
        XCTAssertEqual(blocks.steps([(limit * 0.9, 0)]), [2])
        XCTAssertEqual(blocks.steps([(limit * 0.7, 0)]), [1])
    }

    func testAFrameRunsItsShadersNoMoreThanTheLimitAllows() throws {
        func check(_ positions: [Double], _ turns: Int, _ name: String, camera: String = ".ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])") throws -> Int {
            let body = "float sum = 0; for (int i = 0; i < \(turns); i++) { for (int k = 0; k < \(turns); k++) { sum = sum * 0.5 + 0.25; } } return half4(half3(surface.local * sum), 1);"
            let driver = try draw(.user, Self.material(body, "Mesh(geometry: [\"positions\": \(positions.map { ($0 * 10_000).rounded() / 10_000 })]).material(.shader(\"made\"))", camera: camera)), materials = driver.raster.materials
            XCTAssertLessThanOrEqual(Double(materials.runs) * (materials.machines.first?.cost ?? 0), RasterMaterials3D.work, name)
            return materials.runs
        }
        let strips = (0 ..< 100).flatMap { i -> [Double] in
            let left = Double(i) / 25 - 2, right = left + 0.04
            return [left, -2, 0, right, -2, 0, right, 2, 0, left, -2, 0, right, 2, 0, left, 2, 0]
        }
        let every = try check(strips, 1, "strips")
        XCTAssertGreaterThan(every, 10_000)
        XCTAssertLessThanOrEqual(every, 20_000)
        XCTAssertGreaterThan(try check(strips, 24, "costly strips"), 0)
        func strip(_ low: Double, _ high: Double) -> [Double] { [-2, low, 0, 2, low, 0, 2, high, 0, -2, low, 0, 2, high, 0, -2, high, 0] }
        let small = (0 ..< 6).flatMap { i -> [Double] in
            let left = Double(i) / 4 - 1, right = left + 0.2
            return [left, 1, 0, right, 1, 0, right, 1.2, 0]
        }
        let halves = [strip(-0.02, 0), small, strip(-0.04, -0.02)].flatMap { $0 }
        let thin = try check(halves, 1, "two strips in one row of pixels")
        XCTAssertGreaterThan(thin, 200)
        XCTAssertLessThanOrEqual(thin, 450)
        for turns in [1, 8, 24] {
            let behind = try check([-9, -1, 9, 9, -1, 9, 9, -1, -9, -9, -1, 9, 9, -1, -9, -9, -1, -9], turns, "a floor behind the camera, \(turns) turns",
                                   camera: ".perspective(fov: 90, position: [0, 0, 2], target: [0, 0, 0])")
            XCTAssertGreaterThan(behind, 0)
        }
        var state: UInt64 = 7
        func random() -> Double {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double(state >> 40) / Double(1 << 24) * 4 - 2
        }
        for (count, turns) in [(1, 24), (4, 24), (30, 8), (30, 16), (30, 24), (300, 4), (300, 8), (300, 16)] {
            _ = try check((0 ..< count * 3).flatMap { _ in [random(), random(), random()] }, turns, "\(count) triangles, \(turns) turns")
        }
    }

    func testACostlyMaterialIsShadedInBlocksAndATooCostlyOneDrawsAsLambert() throws {
        func body(_ turns: Int) -> String {
            "float sum = 0; for (int i = 0; i < \(turns); i++) { for (int k = 0; k < \(turns); k++) { sum = sum * 0.5 + 0.25; } } return half4(half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0), 1);"
        }
        func spheres(_ side: Int) -> String {
            (0 ..< side * side).map { i in
                let size: Double = 4 / Double(side), column = Double(i % side) + 0.5, row = Double(i / side) + 0.5
                let x: Double = column * size - 2, y: Double = row * size - 2
                return "Mesh(.sphere).size(\(size)).position([\(x), \(y), 0]).material(.shader(\"made\"))"
            }.joined(separator: "\n")
        }
        func whites(_ side: Int, _ turns: Int) throws -> Int {
            let green = body(turns).replacingOccurrences(of: "half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0)", with: "half3(0, sum * 2, surface.local.x * 0)")
            XCTAssertTrue(green.contains("half3(0, sum"))
            let driver = try draw(.user, Self.material(green, spheres(side))), step = 100 / side, materials = driver.raster.materials
            XCTAssertLessThanOrEqual(Double(materials.runs) * materials.machines[0].cost, RasterMaterials3D.work)
            return (0 ..< side * side).count { i in
                let x: Int = i % side * step + step / 2, y: Int = i / side * step + step / 2
                return pixel(driver, x, y).x > 0
            }
        }
        XCTAssertEqual(try whites(5, 24), 0)
        let squares = (0 ..< 64).map { i -> String in
            let x: Double = Double(i % 8) * 0.5 - 1.75, y: Double = Double(i / 8) * 0.5 - 1.75
            return "Mesh(geometry: \(Self.square)).scale(0.24).position([\(x), \(y), 0]).material(.shader(\"made\"))"
        }.joined(separator: "\n")
        let slow = body(190).replacingOccurrences(of: "half3((surface.local.xy * 0.5 + 0.5) * sum * 2, 0)", with: "half3(0, sum * 2, surface.local.x * 0)")
        let held = try draw(.user, Self.material(slow, squares))
        for i in 0 ..< 64 {
            let x: Int = i % 8 * 25 / 2 + 6, y: Int = i / 8 * 25 / 2 + 6
            let shown = pixel(held, x, y)
            XCTAssertEqual(SIMD3(shown.x, shown.y, shown.z), SIMD3(0, 255, 0), "\(i)")
        }
        let lost = try whites(14, 250)
        XCTAssertGreaterThan(lost, 0)
        XCTAssertLessThan(lost, 196)
    }
}
