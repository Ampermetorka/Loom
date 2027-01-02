import XCTest
import LoomCompiler
@testable import LoomCore

final class DocumentFactsTests: XCTestCase {
    func testTheNodeCountOfADecodedDocumentComesFromTheDecoder() throws {
        let document = try LoomCompiler.compile(#"VStack { Text("a") HStack { Rect() Rect() } }"#)
        XCTAssertEqual(document.nodeCount, 5)
        let decoded = try Document(data: document.encoded())
        XCTAssertEqual(decoded.nodeCount, 5)
        XCTAssertFalse(decoded.usesModelAssets)
        XCTAssertEqual(Document().nodeCount, 1)
    }

    func testADocumentIsWrittenWithTheTitleAndTheMetadataItWasGiven() throws {
        let rows = Value.list((0..<256).map { .record(["id": .int($0)]) }), long = String(repeating: "x", count: 1 << 20)
        var document = try LoomCompiler.compile("meta title = \"Old\"\nmeta width = 320\nText(\"a\")")
        let bytes = document.encoded(), title = document.title
        document.title = title
        XCTAssertEqual(document.encoded(), bytes)
        document.title = "News"
        document.meta["rows"] = rows
        document.meta["long"] = .string(long)
        let read = try Document(data: document.encoded())
        XCTAssertEqual(read, try Document(data: read.encoded()))
        XCTAssertEqual(read.title, "News")
        XCTAssertEqual(read.meta, document.meta)
        XCTAssertEqual(read.meta["width"], .int(320))
        XCTAssertEqual(read.nodeCount, 1)
        XCTAssertEqual(try Document(data: Document(meta: ["rows": rows]).encoded()).meta["rows"], rows)
    }

    func testADecodedDocumentSaysWhatOlderEnginesDontHave() throws {
        let plain = try Document(data: LoomCompiler.compile(#"VStack { Text("a") }"#).encoded())
        XCTAssertEqual(plain.engineFeatures, [])
        let document = try Document(data: LoomCompiler.compile(##"Scene3D(background: "#000") { Model("dog.glb").materialColors(["hood": "#111111"]) }.frame(height: 100)"##).encoded())
        XCTAssertEqual(document.engineFeatures.last, LoomEngineFeature(version: "1.9.0", name: "Model .materialColors"))
    }

    func testTheNameOfAHandlerAsksForItsEngine() throws {
        func features(_ handler: String) throws -> [LoomEngineFeature] {
            try Document(data: LoomCompiler.compile("state count = 0\non \(handler)() { count += 1 }\nRect()").encoded()).engineFeatures
        }
        let composer = LoomEngineFeature(version: "1.3.0", name: "on composerInput or on composerCommand")
        XCTAssertFalse(try features("turn").contains(composer))
        XCTAssertTrue(try features("composerInput").contains(composer))
    }
}
