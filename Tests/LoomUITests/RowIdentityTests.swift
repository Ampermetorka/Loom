import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class RowIdentityTests: LoomUITestCase {
    private static let derived = """
    state rows = []
    state tapped = nil
    ScrollView {
        let shown = filter(rows, r => !r.hidden)
        List(spacing: 0) {
            for row, i in shown key row.key {
                let label = "\\(i):\\(row.title)"
                VStack(spacing: 0) {
                    Text(label).id("label_\\(row.key)")
                    Text(row.subtitle).id("sub_\\(row.key)")
                }.frame(height: 40).fillWidth().id("row_\\(row.key)").onTap { tapped = [row.key, i, count(shown)] }
            }
        }
    }.fillHeight()
    """

    private static let eager = """
    state rows = []
    state tapped = nil
    VStack(spacing: 0) {
        let shown = filter(rows, r => !r.hidden)
        for row, i in shown key row.key {
            let label = "\\(i):\\(row.title)"
            Text(label).frame(height: 20).id("label_\\(row.key)").onTap { tapped = [row.key, i, count(shown)] }
        }
    }
    """

    private func record(_ key: Int, title: String? = nil, hidden: Bool = false) -> Value {
        .record([
            "key": .int(key),
            "title": .string(title ?? "Title \(key)"),
            "subtitle": .string("Subtitle \(key)"),
            "hidden": .bool(hidden),
            "views": .int(key * 10),
            "author": .record(["id": .int(key % 7), "name": .string("Author \(key % 7)")]),
            "tags": .list([.string("a"), .string("b")]),
        ])
    }

    private func make(_ source: String, rows: [Value], height: CGFloat = 600) throws -> LoomView {
        let view = try loomView(source, width: 400, height: height, trust: .app)
        keepWindow(view, deferred: true)
        set(view, "rows", .list(rows))
        return view
    }

    private func tap(_ view: LoomView, _ id: String) throws -> Value? {
        let element = try XCTUnwrap(view.element(id: id))
        view.runtime.perform(action: try XCTUnwrap(element.style.onTap), on: element)
        return view.runtime.value(of: "tapped")
    }

    func testAnUnchangedRowsActionsSeeTheCurrentOuterLocals() throws {
        var rows = (0..<100).map { record($0) }
        let view = try make(Self.derived, rows: rows)
        XCTAssertEqual(try tap(view, "row_7"), .list([.int(7), .int(7), .int(100)]))

        rows = rows.map { $0 }
        rows[90] = record(90, hidden: true)
        rows[91] = record(91, hidden: true)
        let rowUpdates = view.runtime.stats.rowUpdates
        set(view, "rows", .list(rows))
        XCTAssertEqual(view.runtime.stats.rowUpdates - rowUpdates, 0)
        XCTAssertEqual(try tap(view, "row_7"), .list([.int(7), .int(7), .int(98)]))
        XCTAssertEqual(view.element(id: "label_7")?.style.text, "7:Title 7")
    }

    func testEagerRowsFollowOuterLocalsWithoutReevaluatingUnchangedRows() throws {
        var rows = (0..<12).map { record($0) }
        let view = try make(Self.eager, rows: rows)
        rows = rows.map { $0 }
        rows[11] = record(11, hidden: true)
        let rowUpdates = view.runtime.stats.rowUpdates
        set(view, "rows", .list(rows))
        XCTAssertEqual(view.runtime.stats.rowUpdates - rowUpdates, 0)
        XCTAssertNil(view.element(id: "label_11"))
        XCTAssertEqual(try tap(view, "label_4"), .list([.int(4), .int(4), .int(11)]))

        rows = rows.map { $0 }
        rows.swapAt(1, 6)
        set(view, "rows", .list(rows))
        XCTAssertEqual(view.element(id: "label_6")?.style.text, "1:Title 6")
        XCTAssertEqual(view.element(id: "label_1")?.style.text, "6:Title 1")
        XCTAssertEqual(view.element(id: "label_4")?.style.text, "4:Title 4")
        XCTAssertEqual(try tap(view, "label_1"), .list([.int(1), .int(6), .int(11)]))
    }
}
