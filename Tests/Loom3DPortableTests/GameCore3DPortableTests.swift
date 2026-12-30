@testable import Loom3D
import XCTest

final class GameCore3DPortableTests: XCTestCase {
    func testMeshUploadBelongsToItsData() {
        final class Upload: TerrainUpload3D { let vertexBytes = 0 }
        let mesh = MeshEntry(Primitives.box())
        mesh.upload = Upload()
        mesh.update(Primitives.sphere())
        XCTAssertNil(mesh.upload)
        XCTAssertGreaterThan(mesh.triangles, 12)
    }
}
