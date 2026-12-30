import XCTest
import LoomCompiler
@testable import LoomCore

final class PointerCensusRuntimeTests: XCTestCase {
    private func runtime(_ source: String, state: [String: Value] = [:]) throws -> LoomRustSession {
        let rt = LoomRustSession(document: try LoomCompiler.compile(source), initialState: state, trust: .app)
        _ = rt.flush()
        return rt
    }

    private func liveCensus(_ e: Element) -> PointerCensus {
        var census = PointerCensus(of: e)
        for child in e.children { census.formUnion(liveCensus(child)) }
        if let pin = e.pinnedRow?.row, !e.children.contains(where: { $0 === pin }) {
            census.formUnion(liveCensus(pin))
        }
        return census
    }

    private func assertCensusMatchesTree(_ rt: LoomRustSession, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(rt.pointerCensus, liveCensus(rt.root), file: file, line: line)
    }

    func testRestyleKeepsFlagsWhileAnyElementNeedsThem() throws {
        let rt = try runtime("""
        state first = false
        state second = false
        state pointer = false
        state rich = false
        state pick = false
        state act = false
        VStack {
            Rect().frame(width: 20, height: 20).hoverColor(first ? "#00ff00" : "none")
            Rect().frame(width: 20, height: 20).hoverColor(second ? "#00ff00" : "none")
            Rect().frame(width: 20, height: 20).cursor(pointer ? "pointingHand" : "")
            Text("**bold**").markdown(rich)
            Text("pick").selectable(pick)
            if act { Text("go").onTextAction { first = false } }
        }
        """)
        XCTAssertEqual(rt.pointerCensus, [])
        rt.set("first", .bool(true))
        rt.set("second", .bool(true))
        rt.set("pointer", .bool(true))
        rt.set("rich", .bool(true))
        rt.set("pick", .bool(true))
        rt.set("act", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.hoverColor, .cursor, .markupText, .selectableText, .textActions])
        assertCensusMatchesTree(rt)
        rt.set("first", .bool(false))
        rt.set("rich", .bool(false))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.hoverColor, .cursor, .selectableText, .textActions])
        assertCensusMatchesTree(rt)
        rt.set("second", .bool(false))
        rt.set("pointer", .bool(false))
        rt.set("pick", .bool(false))
        rt.set("act", .bool(false))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [])
        assertCensusMatchesTree(rt)
    }

    func testSpansAndStepSliderCountAsPointerCapabilities() throws {
        let rt = try runtime("""
        state spans = false
        state slider = false
        VStack {
            if spans { Text(spans: [["text": "span"]]) }
            if slider { StepSlider(value: 0, steps: ["a", "b"]) }
        }
        """)
        XCTAssertEqual(rt.pointerCensus, [])
        rt.set("spans", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.markupText])
        LoomHostLayout(measurer: FixedMeasurer()).placePage(rt, in: CGSize(width: 320, height: 480))
        let text = try XCTUnwrap(rt.elements { $0.kind == .text && !$0.style.spans.isNull }.values.first?.first)
        var paths: [ObjectIdentifier: [Value]] = [:]
        let path = try XCTUnwrap(rt.pagePath(to: text, &paths))
        var reply = try XCTUnwrap(rt.handle?.observe([.string("rowHandles"), .list([.list(path)])]))
        let owner = try XCTUnwrap(reply.integer(8))
        XCTAssertNotEqual(try XCTUnwrap(reply.count()), Int(UInt32.max))
        XCTAssertTrue(rt.projectedElement(instance: owner) === text)
        rt.set("slider", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.markupText, .cursor])
        assertCensusMatchesTree(rt)
        rt.set("spans", .bool(false))
        rt.set("slider", .bool(false))
        _ = rt.flush()
        XCTAssertNil(rt.projectedElement(instance: owner))
        XCTAssertEqual(rt.pointerCensus, [])
        assertCensusMatchesTree(rt)
    }

    func testMixedRealizeRecycleAndRestyleKeepsCensusExact() throws {
        let items: [Value] = (0..<20).map { .record(["id": .int($0), "hot": .bool($0 % 2 == 0)]) }
        let rt = try runtime("""
        state items = []
        state extra = false
        VStack {
            if extra { Text("chrome").selectable() }
            ScrollView {
                List {
                    for it in items key it.id {
                        Text("row").cursor(it.hot ? "pointingHand" : "").hoverColor(it.hot ? "#010101" : "none")
                    }
                }
            }
        }
        """, state: ["items": .list(items)])
        let rows = try list(rt)
        for i in 0..<6 { _ = rt.realize(rows, row: i) }
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.cursor, .hoverColor])
        assertCensusMatchesTree(rt)
        for i in 0..<6 { rt.unrealize(rows, row: i) }
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [])
        for i in 6..<12 { _ = rt.realize(rows, row: i) }
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.cursor, .hoverColor])
        assertCensusMatchesTree(rt)
        rt.set("extra", .bool(true))
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.cursor, .hoverColor, .selectableText])
        assertCensusMatchesTree(rt)
        for i in 6..<12 { rt.unrealize(rows, row: i) }
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.selectableText])
        assertCensusMatchesTree(rt)
        for i in 1..<8 { _ = rt.realize(rows, row: i) }
        _ = rt.flush()
        XCTAssertEqual(rt.pointerCensus, [.cursor, .hoverColor, .selectableText])
        assertCensusMatchesTree(rt)
    }
}
