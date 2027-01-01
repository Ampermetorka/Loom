import LoomCompiler
import LoomCore
import XCTest

final class PaintOrderTests: XCTestCase {
    func testAnElementKnowsWhetherItHasChildren() throws {
        XCTAssertTrue(try root("VStack { Rect() }").hasChildren)
        XCTAssertFalse(try root("Rect()").hasChildren)
    }
}
