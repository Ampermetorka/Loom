import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SortKeysTests: XCTestCase {
    func testARowThatChangesAfterAQuickSortFindsItsPlace() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        state rows = []
        VStack { for row in sortBy(rows, row => row.name) key row.id { Text(row.name) } }
        """), trust: .app)
        func names(_ element: Element) -> [String] { (element.kind == .text ? [element.style.text] : []) + element.children.flatMap(names) }
        func row(_ id: Int, _ name: String) -> Value { .record(["id": .int(id), "name": .string(name)]) }
        var rows = (0 ..< 40).map { row($0, "Имя \(100 - $0)") }
        runtime.set("rows", .list(rows))
        runtime.flush()
        for (place, name) in [(3, "Аня"), (20, "Яна"), (39, "Имя 80"), (0, "Zoe")] {
            rows[place] = row(place, name)
            XCTAssertTrue(runtime.applyListOps("rows", [.update(key: .int(place), record: rows[place], at: place)]))
            runtime.flush()
            let shown = names(runtime.root)
            let expected = rows.compactMap { value -> String? in if case let .record(row) = value { return row["name"]?.asString } else { return nil } }
            XCTAssertEqual(shown.count, 40)
            XCTAssertEqual(shown, expected.sorted())
        }
    }
}
