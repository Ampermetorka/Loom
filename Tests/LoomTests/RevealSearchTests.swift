import LoomCompiler
@testable import LoomCore
import XCTest

final class RevealSearchTests: XCTestCase {
    func testTheShownAlternativeIsSearchedBeforeTheHiddenOne() throws {
        let list = "ScrollView { List { for row in range(100) key row { Text(\"Row\").id(\"row-\" + row) } } }"
        let runtime = LoomRustSession(document: try LoomCompiler.compile("ViewThatFits { \(list).frame(width: 600)  \(list) }"), trust: .app)
        LoomHostLayout(measurer: FixedMeasurer()).placePage(runtime, in: CGSize(width: 200, height: 30))
        let lists = runtime.lazyForEaches
        XCTAssertEqual(lists.map(\.isInactiveAlternative), [true, false])
        for expected in [lists[1], lists[0]] {
            let row = try XCTUnwrap(runtime.realizeRow(withId: "row-90"))
            XCTAssertTrue(row.parent === expected)
            XCTAssertEqual(runtime.rowKey(of: row), 90)
        }
        XCTAssertNil(runtime.realizeRow(withId: "row-90"))
    }
}
