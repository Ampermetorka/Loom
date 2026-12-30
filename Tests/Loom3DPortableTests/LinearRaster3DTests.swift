@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomSIMD
import XCTest

final class LinearRaster3DTests: XCTestCase {
    private static let side = 80

    private final class Stage {
        let runtime: LoomTestPage
        let driver: SceneDriver3D
        var pictures: [String: SceneSprite3D] = [:]

        init(_ source: String, pictures: [String: SceneSprite3D] = [:]) throws {
            runtime = LoomTestPage(document: try LoomCompiler.compile(source), trust: .app)
            driver = SceneDriver3D(trust: .app)
            self.pictures = pictures
            sync()
        }

        func sync() {
            let found = try? runtime.scene3D(40)
            if let found { driver.sync(found) }
        }

        @discardableResult
        func draw() -> Bool {
            driver.draw(width: LinearRaster3DTests.side, height: LinearRaster3DTests.side) { name in pictures[name] }
        }

        func at(_ x: Int, _ y: Int) -> [Int] { (0..<4).map { Int(driver.pixels[(y * LinearRaster3DTests.side + x) * 4 + $0]) } }
    }

    private static func picture(_ side: Int, _ color: (_ x: Int, _ y: Int) -> SIMD4<UInt8>) throws -> SceneSprite3D {
        let bytes = (0..<side * side).flatMap { at -> [UInt8] in
            let c = color(at % side, at / side)
            return [c.z, c.y, c.x, c.w]
        }
        return try XCTUnwrap(SceneSprite3D(width: side, height: side, bgra: bytes))
    }

    private static func half() throws -> SceneSprite3D { try picture(32) { x, _ in x < 16 ? SIMD4(255, 0, 0, 255) : SIMD4(0, 0, 255, 255) } }

    private func source(_ nodes: String, _ arguments: String = "") -> String {
        "Scene3D(camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0]), shadows: false, linear: true\(arguments)) { \(nodes) }.frame(width: 40, height: 40)"
    }

    private func shot(_ nodes: String, _ arguments: String = "") throws -> Stage {
        let stage = try Stage(source(nodes, arguments), pictures: ["half": Self.half()])
        XCTAssertTrue(stage.draw())
        return stage
    }

    private func assertNear(_ a: [Int], _ b: [Int], _ tolerance: Int = 1, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(zip(a, b).allSatisfy { abs($0 - $1) <= tolerance }, "\(a) is not \(b)", file: file, line: line)
    }

    private let facing = ".size(3).rotation([90, 0, 0])"

    func testASlidingPictureAsksForFramesAndAStillOneDoesNot() throws {
        func stage(_ slide: String, _ arguments: String = "") throws -> Stage {
            try shot("Light(.ambient, intensity: 1) Mesh(.plane)\(facing).material(.gloss(\"#ffffff\", texture: [\"asset\": \"half\", \"wrap\": \"repeat\"\(slide)]))", arguments)
        }
        let slide = ", \"slide\": [\"by\": [0.5, 0], \"span\": 0.4, \"every\": 9]"
        let still = try stage("")
        XCTAssertFalse(still.driver.wantsClock)
        XCTAssertFalse(still.draw())
        let sliding = try stage(slide)
        XCTAssertTrue(sliding.driver.wantsClock)
        assertNear(sliding.at(30, 40), [255, 0, 0, 255])
        for _ in 0..<5 { sliding.driver.advance(0.1) }
        XCTAssertTrue(sliding.draw())
        assertNear(sliding.at(30, 40), [0, 0, 255, 255])
        sliding.driver.advance(0.1)
        XCTAssertTrue(sliding.driver.wantsClock)
        XCTAssertFalse(sliding.draw(), "nothing moves until the next round")
        XCTAssertFalse(try stage(slide, ", paused: true").driver.wantsClock)
    }
}
