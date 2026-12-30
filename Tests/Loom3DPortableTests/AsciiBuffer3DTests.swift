@testable import Loom3D
import LoomModelPayload
import LoomSIMD
import XCTest

final class AsciiBuffer3DTests: XCTestCase {
    private func view(eye: F3 = F3(0, 0, 8), width: Float = 4, height: Float = 4) -> SceneView3D {
        var view = SceneView3D()
        view.eye = eye
        view.ascii = true
        view.viewProj = M3D.ortho(halfWidth: width / 2, halfHeight: height / 2, near: 1, far: 17) * M3D.lookAt(eye: eye, target: .zero)
        return view
    }

    func testMeshesVoxelsAndDoubleSidedModelsShareNodeSets() throws {
        let mesh = ModelPreviewPayload.Mesh(positions: [-0.5, -0.5, 0, 0, 0.5, 0, 0.5, -0.5, 0],
                                            normals: [0, 0, 1, 0, 0, 1, 0, 0, 1], texcoords: [], indices: [0, 1, 2], material: 0)
        let material = ModelPreviewPayload.Material(color: F4(1, 1, 1, 1), metalness: 0, roughness: 1, texture: -1, lighting: .constant, isDoubleSided: true)
        let asset = try Model3DAsset(id: "asciiSign", payload: .init(meshes: [mesh], materials: [material], textures: []))
        let settings = "exposure: 0.75, fill: 0.5, edges: false, detail: 4, tint: \"#FF0000\", tintMix: 0.25"
        let stage = try SceneStage(nodes: """
            Model("asciiSign").position([1.25, 0, 0]).ascii(.water, fill: 0.25)
            Mesh(.box).position([-1.25, 0, 0]).material(.glyphs("#ffffff")).ascii(.hero, \(settings))
            Voxels(palette: ["r": "#ff0000"], size: [1, 1, 1], data: "r", scale: 1).position([0, -0.5, 0]).ascii(.glow, \(settings))
            """)
        stage.scene.modelResolver = { _, _ in asset }
        XCTAssertTrue(stage.scene.refreshPendingModels())
        stage.step(0)
        let raster = SceneRaster3D()
        XCTAssertTrue(raster.draw(stage.scene, view(), width: 64, height: 64))
        let row = 32 * 64
        let box = raster.asciiInfo[row + 12], voxel = raster.asciiInfo[row + 32], model = raster.asciiInfo[row + 52]
        XCTAssertEqual([box.y, voxel.y, model.y], [6, 3, 1])
        XCTAssertEqual([box.z, voxel.z, model.z], [1, 1, 2])
        XCTAssertEqual(model.w, 189)
        XCTAssertEqual(raster.asciiSets.count, 8)
        XCTAssertEqual(raster.asciiTints.count, 8)
        XCTAssertEqual(raster.asciiSets[1], F4(0.75, 0.5, 1, 4))
        XCTAssertEqual(raster.asciiTints[1], F4(AsciiColor.oklab(F3(1, 0, 0)), 0.25))
        XCTAssertEqual(raster.asciiSets[2], F4(1, 0.25, 0, 1))
        XCTAssertEqual(raster.asciiTints[2], .zero)
    }
}
