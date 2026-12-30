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

    func testMinutesSitInTheMiddleOnlyWithSeconds() throws {
        let field = CGSize(width: 22, height: 21), colon = CGSize(width: 4, height: 17), size = CGSize(width: 120, height: 30)
        let short = try XCTUnwrap(LoomTimePickerLayout(size: size, fields: [field, field], separator: colon))
        XCTAssertEqual(short.fields, [CGRect(x: 37, y: 5, width: 22, height: 21), CGRect(x: 68, y: 5, width: 22, height: 21)])
        XCTAssertEqual(short.separators[0], CGRect(x: 62, y: 7, width: 4, height: 17))
        let long = try XCTUnwrap(LoomTimePickerLayout(size: size, fields: [field, field, field], separator: colon))
        XCTAssertEqual(long.fields.map(\.minX), [18, 49, 80])
        XCTAssertEqual(long.separators.map(\.minX), [43, 74])
        XCTAssertNil(LoomTimePickerLayout(size: size, fields: [], separator: colon))
    }
}
