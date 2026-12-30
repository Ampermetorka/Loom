import XCTest
import LoomCompiler
@testable import LoomCore

final class CorePerfOptimizationTests: XCTestCase {
    func testDetachedLazyGridRowsAreParkedAndReusedAfterFilter() throws {
        let source = """
        state items = []
        state query = ""
        VStack {
            let shown = filter(items, it => query == "" || contains(it.tags, query))
            ScrollView {
                LazyGrid(columns: 4, spacing: 4, cellHeight: 40) {
                    for it in shown key it.id {
                        ZStack { Text(it.title) }.background(it.premium ? "accent@0.1" : "clear").cornerRadius(10)
                    }
                }
            }
        }
        """
        let items: [Value] = (0..<24).map { i in
            .record([
                "id": .int(i),
                "title": .string("E\(i)"),
                "tags": .string(i % 2 == 0 ? "heart smile" : "rocket star"),
                "premium": .bool(i % 3 == 0),
            ])
        }
        let rt = try loomRuntime(source, state: ["items": .list(items)], trust: .app)
        let rows = try XCTUnwrap(rt.lazyForEaches.first)
        for i in 0..<24 { _ = rt.realize(rows, row: i) }
        _ = rt.flush()
        rt.set("query", .string("heart"))
        let first = rt.flush()
        XCTAssertEqual(rows.rowCount, 12)
        XCTAssertEqual(first.removed.count, 12)
        final class StubRenderObject {}
        let retained = StubRenderObject()
        first.removed[0].renderObject = retained

        rt.set("query", .string(""))
        let second = rt.flush()
        XCTAssertEqual(rows.rowCount, 24)
        XCTAssertTrue(second.removed.isEmpty)
        for i in 0..<24 { _ = rt.realize(rows, row: i) }
        _ = rt.flush()
        let texts = (0..<24).compactMap { rows.lazyRows?[$0]?.children.first?.children.first?.style.text }
        XCTAssertEqual(texts, (0..<24).map { "E\($0)" })
        XCTAssertFalse((0..<24).contains { rows.lazyRows?[$0] === first.removed[0] })
    }
}
