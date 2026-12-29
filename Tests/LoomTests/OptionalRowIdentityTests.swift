import XCTest
@testable import LoomCore

final class OptionalRowIdentityTests: XCTestCase {
    private func rows(_ runtime: LoomRustSession, _ items: [[String: Value]]) -> [Element] {
        runtime.set("items", .list(items.map { .record(LoomRecord($0)) }))
        _ = runtime.flush()
        var found: Element?
        runtime.root.forEachDescendant { if found == nil, $0.kind == .forEach { found = $0 } }
        return found?.children ?? []
    }

    func testMissingOptionalIdFallsBackToTheKeyField() throws {
        let rt = try runtime("""
        type Item { id: int?, key: string, title: string }
        state items: [Item] = []
        VStack { for item in items { Text(item.title) } }
        """)
        let a: [String: Value] = ["id": .null, "key": .string("a"), "title": .string("A")]
        let b: [String: Value] = ["id": .null, "key": .string("b"), "title": .string("B")]
        let before = rows(rt, [a, b])
        XCTAssertEqual(before.map(\.key), [.string("a"), .string("b")])
        let after = rows(rt, [b, a])
        XCTAssertEqual(after.count, 2)
        XCTAssertTrue(after.first === before.last)
        XCTAssertTrue(after.last === before.first)
    }
}
