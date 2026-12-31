import XCTest
import LoomCompiler
@testable import LoomCore

final class ListOpsRowHeightRefreshTests: XCTestCase {
    func testVisibleLayoutUsesTheSameSessionForAnActionAndAHostEdit() throws {
        let document = try LoomCompiler.compile("state rows = [1, 2]\nList { for row in rows key row { Rect().height(row) } }\non add() { rows.append(3) }")
        let layout = LoomLayoutSession(document: document, measurer: FixedMeasurer(), trust: .app, visibleRowsOnly: true)
        let page = try XCTUnwrap(layout.runtime.pageSession)
        XCTAssertTrue(layout.runtime.handle("add"))
        XCTAssertEqual(page.read(0), .list([.int(1), .int(2), .int(3)]))
        XCTAssertTrue(layout.runtime.applyListOps("rows", [.remove(key: .int(2))]))
        XCTAssertEqual(page.read(0), .list([.int(1), .int(3)]))
        XCTAssertTrue(page === layout.runtime.pageSession)
    }
}
