import LoomCompiler
@testable import LoomCore
import XCTest

final class DropTargetsTests: XCTestCase {
    private func elements(_ source: String) throws -> [String: Element] {
        let session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: FixedMeasurer())
        _ = session.layout(in: CGSize(width: 300, height: 200))
        var found: [String: Element] = [:]
        func visit(_ e: Element) {
            if !e.style.id.isEmpty { found[e.style.id] = e }
            e.children.forEach(visit)
        }
        visit(session.runtime.root)
        return found
    }

    private let nested = """
    state seen = ""
    VStack {
        VStack {
            VStack { Rect().frame(width: 40, height: 40).id("leaf") }.id("plain")
            Rect().frame(width: 40, height: 40).id("text").onDrop { seen = "text" }.dropKinds("text")
            Rect().frame(width: 40, height: 40).id("off").onDrop { seen = "off" }.disabled(true)
        }.id("inner").onDropHover { seen = "inner" }.dropKinds("files,image")
    }.id("outer").onDrop { seen = "outer" }
    """

    func testOnlyEnabledViewsWithAHandlerForTheContentTakeADrop() throws {
        let e = try elements(nested)
        func takers(_ kinds: UInt8) throws -> [String] {
            try ["outer", "inner", "plain", "leaf", "text", "off"].filter { try XCTUnwrap(e[$0]).takesDrop(of: kinds) }
        }
        XCTAssertEqual(try takers(DropKinds.files), ["outer", "inner"])
        XCTAssertEqual(try takers(DropKinds.text), ["outer", "text"])
        XCTAssertEqual(try takers(DropKinds.image | DropKinds.text), ["outer", "inner", "text"])
        XCTAssertEqual(try takers(0), [])
    }
}
