import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class RowDragTests: XCTestCase {
    private let ids = ["a", "b", "c", "d"]

    private func rows(_ ids: [String], count: Int) -> Value {
        .list(ids.map { .record(["id": .string($0), "count": .int(count)]) })
    }

    private func open() throws -> (LoomLayoutSession, Element) {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        state rows = []
        state moved = ""
        VStack(spacing: 0) {
            for row in rows key row.id { Rect().frame(width: 100, height: 40).opacity(1 - row.count * 0.1) }.onMove { moved = "\\(from) \\(to)" }
        }
        """), state: ["rows": rows(ids, count: 0)], measurer: ZeroMeasurer(), visibleRowsOnly: true)
        session.runtime.flush()
        var loop: Element?
        session.runtime.root.forEachDescendant { if $0.kind == .forEach { loop = $0 } }
        return (session, try XCTUnwrap(loop))
    }

    private func lift(_ session: LoomLayoutSession, _ loop: Element) throws -> RowDrag {
        let drag = try XCTUnwrap(RowDrag(loop, loop.children[0], in: session.runtime, down: .zero, slot: CGRect(x: 0, y: 0, width: 100, height: 40)))
        XCTAssertTrue(drag.lift(at: .zero))
        XCTAssertTrue(drag.moveHole(to: 2))
        return drag
    }

    private func update(_ session: LoomLayoutSession, _ ids: [String], count: Int) {
        session.runtime.set("rows", rows(ids, count: count))
        session.runtime.flush()
    }

    func testAForgottenDragDoesNotKeepTheOrder() throws {
        let (session, loop) = try open()
        _ = try lift(session, loop)
        XCTAssertEqual(loop.displayOrder, [1, 2, 0, 3])
        update(session, ids, count: 1)
        XCTAssertNil(loop.displayOrder)
    }
}
