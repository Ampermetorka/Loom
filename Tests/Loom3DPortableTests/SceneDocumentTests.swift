import Loom3D
import LoomCompiler
import LoomCore
import XCTest

final class SceneDocumentTests: XCTestCase {
    func testADocumentWithARepeatedSceneHostsSeveral() throws {
        XCTAssertFalse(LoomSceneDocument.hostsSeveralScenes(try LoomCompiler.compile("Scene3D(shadows: false) { Mesh(.box) }.frame(height: 100)")))
        XCTAssertTrue(LoomSceneDocument.hostsSeveralScenes(try LoomCompiler.compile("VStack { for i in range(3) key i { Scene3D(shadows: false) { Mesh(.box) }.frame(height: 100) } }")))
    }

    func testAPlainSceneNeedsNoNewerPluginEngine() throws {
        XCTAssertNil(LoomSceneDocument.pluginEngine190Feature(try LoomCompiler.compile("Scene3D(background: \"#000\") { Mesh(.box) }.frame(height: 100)")))
    }

    func testPluginEngine190FeaturesAreDetected() throws {
        func feature(_ body: String) throws -> String? {
            LoomSceneDocument.pluginEngine190Feature(try LoomCompiler.compile("Scene3D(background: \"#000\") { \(body) }.frame(height: 100)"))
        }
        XCTAssertNil(try feature("Particles3D(count: 20, glyphs: \"*\") Mesh(.box).material(.glyphs(\"#fff\", alphabet: \"#=\")) Model(\"dog.glb\").color(\"#f00\")"))
        XCTAssertEqual(try feature("Model(\"dog.glb\").materialColors([\"hood\": \"#111111\"])"), "Model .materialColors")
        XCTAssertNotNil(try feature("Particles3D(count: 20, glyphs: \"₿\")"))
        XCTAssertNotNil(try feature("Particles3D(count: 20, glyphs: \"*\", collide: true, splash: [\"glyphs\": \"°\"])"))
        XCTAssertNotNil(try feature("GlyphGrass(area: [2, 2], glyphs: \"↑\")"))
        XCTAssertNotNil(try feature("Mesh(.box).material(.glyphs(\"#fff\", alphabet: \"█\"))"))
        XCTAssertNotNil(try feature("Mesh(.box).material(.glyphs(\"#fff\", alphabets: [\"hood\": [\"alphabet\": \"♥\"]]))"))
        let doc = try LoomCompiler.compile("""
        state hood = "#111111"
        Scene3D(background: "#000") {
            Model("dog.glb").materialColors(["hood": hood])
        }.frame(height: 100)
        """)
        XCTAssertEqual(LoomSceneDocument.pluginEngine190Feature(doc), "Model .materialColors")
        let dynamic = try LoomCompiler.compile("""
        state suffix = "$"
        state n = 20
        Scene3D(background: "#000") {
            Particles3D(count: n, glyphs: "₿" + suffix)
        }.frame(height: 100)
        """)
        XCTAssertNotNil(LoomSceneDocument.pluginEngine190Feature(dynamic), "a glyph string pushed into a 3D node counts")
        let sixteen = (0 ..< 16).map { _ in "Particles3D(count: 10)" }.joined(separator: " ")
        XCTAssertNil(try feature(sixteen))
        XCTAssertEqual(try feature(sixteen + " Particles3D(count: 10)"), "more than 16 Particles3D systems in one document")
    }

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
