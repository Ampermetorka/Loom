@testable import Loom3D
import LoomSIMD
import XCTest

final class ModelRigTests: XCTestCase {
    func testMaterialNamesDropTheirCopyNumber() {
        XCTAssertEqual(ModelMaterial3D.key("Skin.001"), "skin")
        XCTAssertEqual(ModelMaterial3D.key(" Leather.12 "), "leather")
        XCTAssertEqual(ModelMaterial3D.key("v1.5a"), "v1.5a")
        XCTAssertEqual(ModelMaterial3D.key("stone."), "stone.")
    }

    func testUploadReleasesTheVertices() throws {
        final class Upload: ModelUpload3D {}
        let mesh = try XCTUnwrap(Model3DAsset(id: "rig", payload: DemoRig3D.payload()).submeshes.first)
        XCTAssertFalse(mesh.vertices.isEmpty)
        mesh.upload = Upload()
        XCTAssertTrue(mesh.vertices.isEmpty && mesh.indices.isEmpty)
        XCTAssertGreaterThan(mesh.triangles, 0)
    }

    func testTransformsUndoThemselves() {
        let transform = M3D.trs(F3(1, 2, 3), F3(0, 90, 0), F3(2, 1, 1))
        let corner = transform * F4(0.5, 0.5, 0.5, 1)
        for (actual, expected) in zip([corner.x, corner.y, corner.z], [Float(1.5), 2.5, 2]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
        let back = transform.inverse * corner
        for (actual, expected) in zip([back.x, back.y, back.z, back.w], [Float(0.5), 0.5, 0.5, 1]) { XCTAssertEqual(actual, expected, accuracy: 1e-5) }
    }
}
