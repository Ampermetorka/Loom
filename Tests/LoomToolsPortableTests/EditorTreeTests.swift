import LoomCompiler
import LoomCore
@testable import LoomTools
import XCTest

final class EditorTreeModelTests: XCTestCase {
    func testChangingBranchesAdvancesTheHierarchyGeneration() throws {
        let document = try LoomCompiler.compile("""
        state show = false
        VStack {
            if show { Text("Added") } else { Text("Before") }
        }
        """)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        let root = try XCTUnwrap(runtime.root)
        let generation = runtime.hierarchyGeneration
        runtime.set("show", .bool(true))
        _ = runtime.flush()
        XCTAssertNotEqual(runtime.hierarchyGeneration, generation)
        let replacement = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        XCTAssertFalse(replacement.root === root)
    }

    func testReplacingTheSelectedBranchDetachesItsElement() throws {
        let document = try LoomCompiler.compile("""
        state show = true
        VStack {
            if show { Text("Selected").id("selected") } else { Text("Replacement") }
        }
        """)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        let root = try XCTUnwrap(runtime.root)
        let branch = try XCTUnwrap(root.children.first)
        let selected = try XCTUnwrap(branch.children.first)
        XCTAssertEqual(selected.style.id, "selected")
        XCTAssertTrue(selected.parent === branch)
        XCTAssertTrue(branch.parent === root)

        runtime.set("show", .bool(false))
        _ = runtime.flush()
        XCTAssertNil(selected.parent)
    }

    func testRowsUsePreorderWithAnExactLimitAndSharedFlags() throws {
        let document = try LoomCompiler.compile("""
        VStack {
            Text("First").id("first").hidden()
            HStack { Text("Nested").id("nested") }
            Text("Last").id("last")
        }
        """)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .untrusted))
        let root = try XCTUnwrap(runtime.root)
        let rows = EditorTreeModel.rows(root: root, limit: 4) { element, index, depth in
            (element, index, depth)
        }
        XCTAssertEqual(rows.map { "\($0.0.kind)" }, ["vstack", "text", "hstack", "text"])
        XCTAssertEqual(rows.map { $0.0.style.id }, ["", "first", "", "nested"])
        XCTAssertEqual(rows.map(\.1), [0, 1, 2, 3])
        XCTAssertEqual(rows.map(\.2), [0, 1, 1, 2])
        XCTAssertTrue(EditorTreeModel.rows(root: root, limit: 0) { element, _, _ in element }.isEmpty)

        let first = try XCTUnwrap(rows.dropFirst().first?.0)
        first.rendered = false
        XCTAssertEqual(EditorTreeModel.flags(first), "hidden")
        let nested = try XCTUnwrap(rows.last?.0)
        nested.rendered = false
        XCTAssertEqual(EditorTreeModel.flags(nested), "culled")
        nested.rendered = true
        XCTAssertEqual(EditorTreeModel.flags(nested), "")
    }
}
