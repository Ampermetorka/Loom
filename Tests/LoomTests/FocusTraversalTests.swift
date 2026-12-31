import LoomCompiler
@testable import LoomCore
import LoomGeometry
import XCTest

final class FocusTraversalTests: XCTestCase {
    private let size = CGSize(width: 300, height: 200)

    private func session(_ source: String) throws -> LoomLayoutSession {
        let session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: FixedMeasurer())
        _ = session.layout(in: size)
        return session
    }

    private func button(in root: Element) -> Element? {
        root.kind == .button ? root : root.children.lazy.compactMap { self.button(in: $0) }.first
    }

    func testPagerUsesTheSelectedPageEvenThroughARepeatingGroup() throws {
        let session = try session("""
        state page = 0
        VStack {
            TextField("Before").id("before")
            Pager(selection: $page) {
                for i in range(2) { VStack { TextField("Edit").id("field\\(i)") } }
            }.frame(height: 80)
            Button("After") {}.id("after")
        }
        """)
        let runtime = session.runtime
        let field = try XCTUnwrap(runtime.root.descendant(id: "field0"))
        XCTAssertTrue(LoomFocusTraversal.isVisible(field, in: runtime, forTab: true))
        runtime.set("page", .int(1))
        _ = session.layout(in: size)
        XCTAssertFalse(LoomFocusTraversal.isVisible(field, in: runtime, forTab: false))
    }

    func testFocusedFieldUsesItsOwnIdOrTheNearestNamedAncestor() throws {
        let session = try session("""
        VStack {
            VStack {
                TextField("First")
                TextField("Second").id("input")
            }.id("group")
        }.id("outer")
        """)
        let fields = try XCTUnwrap(session.runtime.root.descendant(id: "group")).children
        XCTAssertEqual(fields.map { LoomFocusTraversal.fieldId($0) }, ["group", "input"])
    }

    func testAlternativeSelectionAndTabOptOutAreIndependent() throws {
        let session = try session("""
        state include = true
        ViewThatFits {
            VStack { TextField("Wide").id("wide") }.frame(minWidth: 500)
            VStack { TextField("Narrow").id("narrow") }.focusable(include)
        }
        """)
        let runtime = session.runtime
        let narrow = try XCTUnwrap(runtime.root.descendant(id: "narrow"))
        runtime.set("include", .bool(false))
        _ = session.layout(in: size)
        XCTAssertFalse(LoomFocusTraversal.isVisible(narrow, in: runtime, forTab: true))
        XCTAssertTrue(LoomFocusTraversal.isVisible(narrow, in: runtime, forTab: false))
        _ = session.layout(in: CGSize(width: 600, height: 200))
        XCTAssertFalse(LoomFocusTraversal.isVisible(narrow, in: runtime, forTab: false))
    }

    func testTheRingFollowsTheFramesAHostDraws() throws {
        let session = try session("ScrollView { VStack(spacing: 0) { Button(\"Close\") {}.frame(width: 40, height: 20) } }")
        let runtime = session.runtime
        let button = try XCTUnwrap(button(in: runtime.root))
        let moved = { (e: Element) in LoomFocusTraversal.absoluteFrame(e).offsetBy(dx: 10, dy: 30) }
        let ring = try XCTUnwrap(LoomFocusTraversal.ring(around: button, in: runtime, drawn: moved))
        XCTAssertEqual(ring.frame, moved(button).insetBy(dx: -3, dy: -3).intersection(moved(runtime.root).insetBy(dx: -3, dy: -3)))
        let away = { (e: Element) in LoomFocusTraversal.absoluteFrame(e).offsetBy(dx: 0, dy: e === button ? 500 : 0) }
        XCTAssertNil(LoomFocusTraversal.ring(around: button, in: runtime, drawn: away))
    }

    func testAHiddenOrRemovedViewHasNoRing() throws {
        let session = try session("""
        state own = false
        state outer = false
        state shown = true
        ScrollView { VStack(spacing: 0) { if shown { HStack { Button("Close") {}.hidden(own) }.hidden(outer) } } }
        """)
        let runtime = session.runtime
        let button = try XCTUnwrap(button(in: runtime.root))
        func ring() -> CGRect? {
            _ = session.layout(in: size)
            return LoomFocusTraversal.ring(around: button, in: runtime)?.frame
        }
        XCTAssertNotNil(ring())
        for name in ["own", "outer"] {
            runtime.set(name, .bool(true))
            XCTAssertNil(ring(), name)
            runtime.set(name, .bool(false))
            XCTAssertNotNil(ring(), name)
        }
        runtime.set("shown", .bool(false))
        XCTAssertNil(ring())
    }

    func testRevealUsesTheUpdatedInnerOffsetBeforeScrollingTheParent() throws {
        let session = try session("""
        ScrollView {
            VStack(spacing: 0) {
                Rect().frame(height: 220)
                ScrollView {
                    VStack(spacing: 0) {
                        Rect().frame(height: 160)
                        Button("Nested") {}.frame(height: 32)
                        Rect().frame(height: 160)
                    }.fillWidth()
                }.frame(height: 96).id("inner")
                Rect().frame(height: 400)
            }.fillWidth()
        }.id("outer")
        """)
        let runtime = session.runtime
        let button = try XCTUnwrap(button(in: runtime.root))
        XCTAssertNil(LoomFocusTraversal.ring(around: button, in: runtime))
        var moved: [String] = []
        LoomFocusTraversal.reveal(button) { parent, delta in
            moved.append(parent.style.id)
            parent.scrollOffset.y += delta
        }
        XCTAssertEqual(moved, ["inner", "outer"])
        let ring = try XCTUnwrap(LoomFocusTraversal.ring(around: button, in: runtime))
        XCTAssertEqual(ring.frame.maxY, LoomFocusTraversal.absoluteFrame(runtime.root).maxY - 5)
        XCTAssertEqual(ring.frame.height, 38)
        XCTAssertGreaterThanOrEqual(ring.radius, 4)
    }

    func testAButtonInAPinnedHeaderHasItsRingWhereTheHeaderIsDrawnAndNeedsNoScrolling() throws {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        state rows = map(range(100), i => ["id": i, "header": i % 50 == 0])
        ScrollView { List(spacing: 0) { for r in rows key r.id {
            if r.header { HStack { Button("Clear") { }.id("clear-\\(r.id)") }.frame(height: 30).fillWidth().sticky() }
            else { Text("Row \\(r.id)").frame(height: 30).fillWidth() }
        } } }
        """, trust: .app), measurer: FixedMeasurer(), trust: .app, visibleRowsOnly: true)
        _ = session.layout(in: size)
        let runtime = session.runtime, scroll: Element = runtime.root, rows = runtime.lazyForEaches[0]
        scroll.scrollOffset.y = 600
        _ = session.layout(in: size)
        let (header, dy) = try XCTUnwrap(rows.headerPin)
        XCTAssertEqual(header, 0)
        rows.pinnedRow = (try XCTUnwrap(runtime.realize(rows, row: header)), dy)
        session.engine.placePage(runtime, in: size, realizedRowsOnly: true)
        var found: Element?
        scroll.forEachDescendant { if $0.style.id == "clear-0" { found = $0 } }
        let clear = try XCTUnwrap(found)
        let layoutFrame = LoomFocusTraversal.absoluteFrame(clear)
        let frame = layoutFrame.offsetBy(dx: 0, dy: 600)
        XCTAssertGreaterThanOrEqual(frame.minY, 0)
        XCTAssertLessThanOrEqual(frame.maxY, 30)
        let ring = try XCTUnwrap(LoomFocusTraversal.ring(around: clear, in: runtime))
        XCTAssertEqual(ring.frame, frame.insetBy(dx: -3, dy: -3))
        var moved: [CGFloat] = []
        LoomFocusTraversal.reveal(clear) { _, delta in moved.append(delta) }
        XCTAssertEqual(moved, [])
        rows.pinnedRow = nil
        XCTAssertEqual(LoomFocusTraversal.absoluteFrame(clear), layoutFrame)
        XCTAssertNil(LoomFocusTraversal.ring(around: clear, in: runtime))
    }
}
