import XCTest
import LoomCompiler
@testable import LoomCore

final class DocumentFactsTests: XCTestCase {
    func testTheNodeCountOfADecodedDocumentComesFromTheDecoder() throws {
        var document = try LoomCompiler.compile(#"VStack { Text("a") HStack { Rect() } }"#)
        XCTAssertEqual(document.nodeCount, document.nodes.count)
        var decoded = try Document(data: document.encoded())
        XCTAssertEqual(decoded.nodeFacts.flags.count, decoded.nodes.count)
        XCTAssertEqual(decoded.nodeCount, decoded.nodes.count)
        XCTAssertFalse(decoded.usesModelAssets)
        decoded.nodes.append(decoded.nodes[0])
        XCTAssertEqual(decoded.nodeCount, decoded.nodes.count)
        document.nodes = []
        XCTAssertEqual(document.nodeCount, 0)
    }

    func testADecodedDocumentSaysWhatOlderEnginesDontHave() throws {
        let plain = try Document(data: LoomCompiler.compile(#"VStack { Text("a") }"#).encoded())
        XCTAssertEqual(plain.engineFeatures, [])
        var document = try Document(data: LoomCompiler.compile(##"Scene3D(background: "#000") { Model("dog.glb").materialColors(["hood": "#111111"]) }.frame(height: 100)"##).encoded())
        XCTAssertEqual(document.engineFeatures.last, LoomEngineFeature(version: "1.9.0", name: "Model .materialColors"))
        document.functions = ["plugin.pay"]
        XCTAssertTrue(document.engineFeatures.contains(LoomEngineFeature(version: "1.9.0", name: "plugin.pay")))
    }
}
