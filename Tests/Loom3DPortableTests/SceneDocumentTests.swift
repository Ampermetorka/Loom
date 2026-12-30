import Loom3D
import LoomCompiler
import LoomCore
import XCTest

final class SceneDocumentTests: XCTestCase {
    func testEditorCatalogAndHeightSourceCompletion() throws {
        let entry = try XCTUnwrap(LoomDocCatalog.viewEntries.first { $0.name == "Terrain" })
        XCTAssertEqual(entry.sourceLocation, .languageDoc(topic: "scene3d", section: "Terrain"))
        for (prefix, expected) in [("Scene3D(camera: .ortho) { Ter", ["Terrain"]),
                                   ("Scene3D(camera: .ortho) { Terrain(style: .", ["smooth", "blocks"]),
                                   ("Scene3D(camera: .ortho) { Terrain(height: .", ["noise", "grid", "flat"])] {
            let items = LoomCompletion.complete(prefix, cursor: prefix.utf16.count, data: LoomCompletionData()).items.map(\.label)
            XCTAssertTrue(Set(expected).isSubset(of: Set(items)), "\(prefix): \(items)")
        }
    }
}
