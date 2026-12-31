@testable import LoomCore
import XCTest

final class CursorNameRulesTests: XCTestCase {
    func testCanonicalNamesAndAliases() {
        XCTAssertEqual(LoomCursorName.allCases.count, 20)
        for cursor in LoomCursorName.allCases {
            XCTAssertEqual(LoomCursorName(named: cursor.rawValue), cursor)
        }
        XCTAssertEqual(LoomCursorName(named: "pointer"), .pointingHand)
        XCTAssertEqual(LoomCursorName(named: "hand"), .pointingHand)
        XCTAssertEqual(LoomCursorName(named: "text"), .iBeam)
        XCTAssertEqual(LoomCursorName(named: "ibeam"), .iBeam)
        XCTAssertEqual(LoomCursorName(named: "ew"), .resizeLeftRight)
        XCTAssertEqual(LoomCursorName(named: "resizeHorizontal"), .resizeLeftRight)
        XCTAssertEqual(LoomCursorName(named: "resizeVertical"), .resizeUpDown)
        XCTAssertNil(LoomCursorName(named: ""))
        XCTAssertNil(LoomCursorName(named: "telepathy"))
    }
}
