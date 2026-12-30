import XCTest
@testable import LoomCore
import LoomCompiler
import LoomBridge

final class PageScopeTests: XCTestCase {
    func testHeadlessPageReadsTheUpdatedTreeAndCallsItsLibrary() throws {
        let libs = LoomLibraries([LoomLibrary(name: "api", summary: "", functions: [LoomFunction("save", ["value"], kind: .action, summary: "")])])
        var saved: [Value] = []
        libs.implementAction("api.save") { args, call in XCTAssertTrue(call.origin === self); saved += args }
        let doc = try LoomCompiler.compile("import api\nstate n = 1\nText(str(n)).id(\"label\")\non add() { n += 1; api.save(n) }", libraries: libs, trust: .app)
        XCTAssertNil(LoomHeadlessPage.start(document: doc, libraries: libs, trust: .app, defaultAwaitTimeout: 0))
        let page = try XCTUnwrap(LoomHeadlessPage.start(document: doc, initialState: ["n": 5], libraries: libs, trust: .app, defaultAwaitTimeout: 2))
        page.origin = self
        XCTAssertEqual(page.element("label")?.style.text, "5")
        XCTAssertTrue(page.handle("add"))
        XCTAssertEqual(page.element("label")?.style.text, "6")
        XCTAssertEqual(saved, [try XCTUnwrap(page.value(of: "n"))])
    }

    func testMalformedEffectsDoNotPublishChanges() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("state n = 0\nRect()"), trust: .app)
        let page = try XCTUnwrap(runtime.pageSession)
        page.dirty = false
        var reader = LoomRustReader([0,0,0,0, 0,0,0,0,0,0,240,127, 1,0,0,0, 0,0,0,0, 1,0,0,0, 3])
        XCTAssertNil(page.deliver(&reader, nil, [], nil))
        XCTAssertEqual(page.failure as? LoomPageFailure, .invalid)
        var packet: [UInt8] = [0,0,0,0, 3, 4,0,0,0]
        XCTAssertFalse(page.acceptInput(&packet, events: []))
        XCTAssertEqual(packet, [0,0,0,0, 3, 4,0,0,0])
        XCTAssertFalse(page.dirty)
    }
}
