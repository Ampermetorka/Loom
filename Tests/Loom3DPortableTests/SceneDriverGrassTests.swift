@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomSIMD
import XCTest

final class SceneDriverGrassTests: XCTestCase {
    private let driver = SceneDriver3D(trust: .user)

    private func stage(_ nodes: String, states: String = "", eye: String = "[0, 0, 10]", lights: String = "Light(.ambient, intensity: 1)", trust: LoomTrust = .user) throws -> LoomTestPage {
        let document = try LoomCompiler.compile("""
        state stopped = false
        state linearLight = false
        state gustLevel = 1
        \(states)
        Scene3D(camera: .ortho(size: 4, position: \(eye), target: [0, 0, 0]), background: "#000000", paused: stopped, linear: linearLight, gust: gustLevel) {
            \(lights)
            \(nodes)
        }.frame(width: 96, height: 96)
        """)
        return LoomTestPage(document: document, trust: trust)
    }

    private func draw(_ runtime: LoomTestPage, on target: SceneDriver3D? = nil, sprite: SceneSprite3D? = nil) throws {
        let element = try runtime.scene3D(96)
        let active = target ?? driver
        active.sync(element)
        XCTAssertTrue(active.draw(width: 96, height: 96) { _ in sprite })
    }

    private func pixel(_ x: Int, _ y: Int, on target: SceneDriver3D? = nil) -> SIMD3<UInt8> {
        let pixels = (target ?? driver).pixels, i = (y * 96 + x) * 4
        guard pixels.indices.contains(i + 2) else { XCTFail("No image"); return .zero }
        return SIMD3(pixels[i], pixels[i + 1], pixels[i + 2])
    }

    private let solid: SceneGlyph3D = { _, w, h, _ in Array(repeating: 255, count: w * h) }

    func testAsciiGrassOnlyReplacesTheDepthAndStyleOfVisibleInk() throws {
        let stage = try SceneStage(nodes: """
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#00ff00"], glyphs: "|").position([0.5, -0.5, 0.5]).ascii(.grass, exposure: 0.75, fill: 0.25, edges: false, tint: "#00ff00", tintMix: 0.5)
        Mesh(.box).size([3, 3, 0.2]).position([0, 0, -1]).material(.unlit("#ff0000")).ascii(.water, fill: 0.5)
        Mesh(.box).size([1, 0.3, 0.2]).position([0, 0.45, 2]).material(.unlit("#0000ff")).ascii(.plain)
        """)
        stage.step(0)
        var view = SceneView3D()
        view.eye = F3(0, 0, 8)
        view.viewProj = M3D.ortho(halfWidth: 2, halfHeight: 2, near: 1, far: 17) * M3D.lookAt(eye: view.eye, target: .zero)
        view.ascii = true
        let raster = SceneRaster3D()
        raster.glyphMask = { _, w, h, _ in (0..<(w * h)).map { $0 % w < w / 2 ? 255 : 0 } }
        XCTAssertTrue(raster.draw(stage.scene, view, width: 96, height: 96))
        let front = 37 * 96 + 43, ink = 48 * 96 + 43, gap = 48 * 96 + 53
        XCTAssertEqual(raster.pixels[front * 4 + 2], 255)
        XCTAssertGreaterThan(raster.pixels[ink * 4 + 1], 120)
        XCTAssertEqual(raster.pixels[gap * 4], 255)
        XCTAssertLessThan(raster.asciiDepth[front], raster.asciiDepth[ink])
        let heightAboveRoot: Float = 0.5 - 0.5 * 4 / 96
        let z = -heightAboveRoot * 0.5 / view.eye.z
        XCTAssertEqual(raster.asciiDepth[ink], (view.eye.z - z - 1) / 16, accuracy: 1e-5)
        XCTAssertGreaterThan(raster.asciiDepth[gap], raster.asciiDepth[ink])
        XCTAssertEqual(raster.asciiInfo[front].y, AsciiNodeStyle.plain.rawValue)
        XCTAssertEqual(raster.asciiInfo[ink], SIMD4(128, AsciiNodeStyle.grass.rawValue, 2, 230))
        XCTAssertEqual(raster.asciiInfo[gap].y, AsciiNodeStyle.water.rawValue)
        XCTAssertEqual(raster.asciiInfo[gap].z, 1)
        XCTAssertEqual(raster.asciiSets[2], F4(0.75, 0.25, 1, 1))
        XCTAssertEqual(raster.asciiTints[2], F4(AsciiColor.oklab(F3(0, 1, 0)), 0.5))
    }

    func testSwitchingAsciiOnAndOffKeepsTheGrassAndRestoresTheOriginalPicture() throws {
        let document = try LoomCompiler.compile("""
        state effect = false
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), background: "#000000", shadows: false) {
            Light(.ambient, intensity: 1)
            GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, colors: ["#00ff00"]).position([0.5, -0.5, 0.5]).ascii(.plain, exposure: 0.5)
        }.ascii(effect, cell: [4, 6], animate: false).frame(width: 96, height: 96)
        """)
        let runtime = LoomTestPage(document: document, trust: .user)
        driver.glyphMask = solid
        try draw(runtime)
        let original = driver.pixels, green = pixel(48, 48).y
        runtime.set("effect", .bool(true))
        try draw(runtime)
        XCTAssertEqual(Int(pixel(48, 48).y), Int(green) / 2, accuracy: 3)
        XCTAssertGreaterThan(pixel(48, 48).y, 60)
        XCTAssertFalse(driver.wantsClock)
        runtime.set("effect", .bool(false))
        try draw(runtime)
        XCTAssertEqual(driver.pixels, original)
    }

    func testClosingAHoleRevealsABladeWhoseTipBendsAwayFromAPusher() throws {
        let runtime = try stage("""
        Mesh(.box).size(0.1).position([x, -1.5, 0]).id("runner")
        GlyphGrass(area: [1, 1], density: 1, height: 1, patches: 0, sway: 0, holes: holes, push: ["runner"]).position([0.5, -0.5, 0.5])
        """, states: "state holes = [[-0.5, -0.5, 1]]\nstate x = -0.1")
        driver.glyphMask = solid
        try draw(runtime)
        XCTAssertEqual(pixel(48, 58), .zero)
        runtime.set("holes", .list([]))
        try draw(runtime)
        XCTAssertGreaterThan(pixel(48, 58).y, 0)
        XCTAssertGreaterThan(pixel(66, 45).y, 0)
        XCTAssertEqual(pixel(29, 45), .zero)
        runtime.set("x", .double(0.1))
        try draw(runtime)
        XCTAssertGreaterThan(pixel(48, 58).y, 0)
        XCTAssertGreaterThan(pixel(29, 45).y, 0)
        XCTAssertEqual(pixel(66, 45), .zero)
        XCTAssertFalse(driver.wantsClock)
    }

    func testUserBudgetIsSharedAndSkipsHiddenFields() throws {
        let runtime = try stage("""
        GlyphGrass(area: [200, 400], density: 1, patches: 0, glyphs: "a").visible(first)
        GlyphGrass(area: [1, 1], density: 1, patches: 0, height: 1, glyphs: "b").position([0.5, -0.5, 0.5])
        """, states: "state first = true")
        var requests: [String] = []
        driver.glyphMask = { text, w, h, _ in
            requests.append(text)
            return text == "a" ? [0] : Array(repeating: 255, count: w * h)
        }
        try draw(runtime)
        XCTAssertEqual(driver.scene.nodes.compactMap { $0.grass?.cards.count }, [80_000, 1])
        XCTAssertEqual(requests, ["a"])
        XCTAssertEqual(pixel(48, 48), .zero)
        XCTAssertFalse(driver.wantsClock)
        runtime.set("first", .bool(false))
        try draw(runtime)
        XCTAssertEqual(requests, ["a", "b"])
        XCTAssertGreaterThan(pixel(48, 48).y, 0)
        XCTAssertTrue(driver.wantsClock)
    }
}
