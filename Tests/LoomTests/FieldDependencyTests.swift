import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class FieldDependencyTests: XCTestCase {
    private func element(_ rt: LoomRustSession, _ id: String) -> Element? { rt.root.descendant(id: id) }

    func testAValueTooLongToHandOverLeavesTheOtherExpressionsAlone() throws {
        let rt = try loomRuntime("""
        state title = "old"
        state note = ""
        VStack { Text(title + "!").id("title") }
        """, trust: .app)
        rt.set("note", .string(String(repeating: "a", count: 1 << 20 + 1)))
        rt.set("title", .string("new"))
        _ = rt.flush()
        XCTAssertEqual(element(rt, "title")?.style.text, "new!")
    }

    private func selectorRuntime() throws -> LoomRustSession {
        return try loomRuntime("""
        state selected = ""
        state rows = []
        List {
            for row in rows key row.id {
                Rect().hidden(selected == row.group)
            }
        }
        """, trust: .app)
    }

    private func selectorRow(_ id: Int, group: Value) -> Value {
        .record(["id": .int(id), "group": group])
    }

    func testRemovingLastRowReleasesSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "retired")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
            _ = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        }
        rt.unrealize(list, row: 0)
        rt.set("rows", .list([]))
        _ = rt.flush()
        withExtendedLifetime(rt) { XCTAssertNil(released) }
    }

    func testRebindingRowReleasesPreviousSelectorKey() throws {
        let rt = try selectorRuntime()
        let list = try XCTUnwrap(rt.lazyForEaches.first)
        weak var released: LoomParsedSpans?
        do {
            let group = LoomParsedSpans(plain: "previous")
            released = group
            rt.set("rows", .list([selectorRow(1, group: .spans(group))]))
            _ = rt.flush()
        }
        let rect = try XCTUnwrap(rt.realize(list, row: 0)?.children.first)
        rt.set("rows", .list([selectorRow(1, group: .string("current"))]))
        _ = rt.flush()
        XCTAssertTrue(rt.realize(list, row: 0)?.children.first === rect)
        XCTAssertNil(released)
        XCTAssertFalse(rect.style.hidden)
        rt.set("selected", .string("current"))
        _ = rt.flush()
        XCTAssertTrue(rect.style.hidden)
    }
}
