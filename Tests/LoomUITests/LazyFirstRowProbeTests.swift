import XCTest
@testable import LoomUI

final class LazyFirstRowProbeTests: LoomUITestCase {
    func testLazyMarginMetaSetsTheViewsMargin() throws {
        XCTAssertEqual(try shown(loomView("meta lazyMargin = 0.5\nText(\"\")", width: 300, height: 800, encoded: true)).lazyMargin, 0.5)
        XCTAssertEqual(try shown(loomView("Text(\"\")", width: 300, height: 800, encoded: true)).lazyMargin, 1.5)
    }
}
