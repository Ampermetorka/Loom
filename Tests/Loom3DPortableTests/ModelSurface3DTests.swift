@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomModelPayload
import XCTest

final class ModelSurface3DTests: XCTestCase {
    private typealias Payload = ModelPreviewPayload
    private let driver = SceneDriver3D(trust: .app)

    private func quad(z: Float, side: Float = 1, material: Int32, flipped: Bool = false, reach: Float = 1) -> Payload.Mesh {
        Payload.Mesh(positions: [-side, -side, z, side, -side, z, side, side, z, -side, side, z], normals: [0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1],
                     texcoords: [0, 0, reach, 0, reach, 1, 0, 1], indices: flipped ? [2, 1, 0, 3, 2, 0] : [0, 1, 2, 0, 2, 3], material: material)
    }

    private func paint(_ color: SIMD4<Float>, texture: Int32 = -1, doubleSided: Bool = false, coverage: Payload.Coverage = .opaque,
                       wrap: Payload.Wrap = .init(), emission: Payload.Emission = .init(), lighting: Payload.Lighting = .constant) -> Payload.Material {
        Payload.Material(color: color, metalness: 0, roughness: 1, texture: texture, lighting: lighting, isDoubleSided: doubleSided,
                         coverage: coverage, wrap: wrap, emission: emission)
    }

    private func draw(_ meshes: [Payload.Mesh], _ materials: [Payload.Material], modifiers: String = "") throws {
        let asset = try Model3DAsset(id: "model", payload: Payload(meshes: meshes, materials: materials, textures: []))
        driver.scene.modelResolver = { _, _ in asset }
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 5], target: [0, 0, 0]), background: "#0000ff", shadows: false) {
            Light(.ambient, intensity: 0)
            Light(.directional, intensity: 0, direction: [0, 0, -1])
            Model("model")\(modifiers)
        }.frame(width: 100, height: 100)
        """), trust: .app)
        let container = try runtime.scene3D(100)
        driver.sync(container)
        XCTAssertTrue(driver.draw(width: 100, height: 100))
    }

    func testAGlyphMaterialReplacesTheSurfaceOfTheModel() throws {
        driver.glyphProvider = { _, w, h, _ in (0..<w * h).map { $0 % w < w / 2 ? 255 : 0 } }
        for coverage in [Payload.Coverage.blend, .mask(cutoff: 0.9)] {
            let glyphs = ".material(.glyphs(\"#ffffff\", alphabet: \"X\", cutout: 0.5))"
            try draw([quad(z: 0, material: 0)], [paint([1, 0, 0, 0.5])], modifiers: glyphs)
            let plain = driver.pixels
            try draw([quad(z: 0, material: 0)], [paint([1, 0, 0, 0.5], coverage: coverage)], modifiers: glyphs)
            XCTAssertTrue(driver.pixels == plain)
        }
    }
}
