import LoomCore
import XCTest
@testable import LoomUI

final class TextDirectionTests: XCTestCase {
    func testRightToLeftScalars() {
        XCTAssertTrue(LoomTextDirection.startsRightToLeft("\u{05D0}"))
        XCTAssertTrue(LoomTextDirection.startsRightToLeft("\u{0627}"))
        XCTAssertFalse(LoomTextDirection.startsRightToLeft("a"))
        XCTAssertFalse(LoomTextDirection.startsRightToLeft("Я"))
    }
}
