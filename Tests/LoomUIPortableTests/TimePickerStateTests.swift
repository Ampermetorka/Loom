@testable import LoomCore
import XCTest
@testable import LoomUI

final class TimePickerStateTests: XCTestCase {
    func testTimesReadAndWriteRecordsWithOptionalSeconds() {
        let time = LoomTimeValue(["hours": 9, "minutes": 5, "seconds": .null])
        XCTAssertEqual(time, LoomTimeValue(hours: 9, minutes: 5))
        XCTAssertEqual(time.digits, ["09", "05"])
        let full = LoomTimeValue(hours: 9, minutes: 5, seconds: 40)
        XCTAssertEqual(full.digits, ["09", "05", "40"])
        XCTAssertEqual(LoomTimeValue(full.value), full)
        XCTAssertEqual(LoomTimeValue(.null), LoomTimeValue(hours: 0, minutes: 0))
    }
}
