@testable import LoomCore
import XCTest
@testable import LoomUI

final class TimePickerStateTests: XCTestCase {
    private func editing(_ time: LoomTimeValue, field: Int = 0) -> LoomTimePickerState {
        var state = LoomTimePickerState()
        XCTAssertTrue(state.show(time))
        XCTAssertTrue(state.beginFocus(at: field, enabled: true))
        return state
    }

    private func type(_ digits: [Int], in state: inout LoomTimePickerState) {
        for digit in digits { XCTAssertNotNil(state.typeText(String(digit))) }
    }

    func testTimesReadAndWriteRecordsWithOptionalSeconds() {
        let time = LoomTimeValue(["hours": 9, "minutes": 5, "seconds": .null])
        XCTAssertEqual(time, LoomTimeValue(hours: 9, minutes: 5))
        XCTAssertEqual(time.digits, ["09", "05"])
        let full = LoomTimeValue(hours: 9, minutes: 5, seconds: 40)
        XCTAssertEqual(full.digits, ["09", "05", "40"])
        XCTAssertEqual(LoomTimeValue(full.value), full)
        XCTAssertEqual(LoomTimeValue(.null), LoomTimeValue(hours: 0, minutes: 0))
    }

    func testCopiesKeepIndependentPendingDigits() {
        var original = editing(LoomTimeValue(hours: 9, minutes: 5, seconds: 0))
        XCTAssertEqual(original.typeText("1")?.hours, 1)
        var copy = original
        XCTAssertTrue(copy.select(2))
        XCTAssertEqual(copy.typeText("7")?.seconds, 7)
        XCTAssertEqual(original.typeText("8"), LoomTimeValue(hours: 18, minutes: 5, seconds: 0))
        XCTAssertEqual(copy.time.hours, 1)
    }

    func testTwoDigitsFillAFieldAndMoveOn() {
        var state = editing(LoomTimeValue(hours: 9, minutes: 5))
        type([1, 7], in: &state)
        XCTAssertEqual(state.time, LoomTimeValue(hours: 17, minutes: 5))
        XCTAssertEqual(state.focusedField, 1)
        type([7, 5], in: &state)
        XCTAssertEqual(state.time, LoomTimeValue(hours: 17, minutes: 59))
        XCTAssertEqual(state.focusedField, 0)
        type([2, 9], in: &state)
        XCTAssertEqual(state.time.hours, 23)
    }

    func testALeadingZeroIsTheFirstDigitOfAField() {
        for (digits, time) in [
            ([0, 9, 3, 0], LoomTimeValue(hours: 9, minutes: 30)), ([0, 8, 0, 5], LoomTimeValue(hours: 8, minutes: 5)),
            ([0, 0, 1, 5], LoomTimeValue(hours: 0, minutes: 15)), ([1, 0, 0, 0], LoomTimeValue(hours: 10, minutes: 0)),
        ] {
            var state = editing(LoomTimeValue(hours: 12, minutes: 45))
            type(digits, in: &state)
            XCTAssertEqual(state.time, time)
            XCTAssertEqual(state.focusedField, 0)
        }
        var state = editing(LoomTimeValue(hours: 12, minutes: 45, seconds: 50))
        type([0, 9, 0, 5, 0, 7], in: &state)
        XCTAssertEqual(state.time, LoomTimeValue(hours: 9, minutes: 5, seconds: 7))
    }

    func testTypingTextReplacesAppendsAndHonoursBusyAndEnabled() {
        var state = editing(LoomTimeValue(hours: 9, minutes: 5))
        XCTAssertNil(state.typeText("1", busy: true))
        XCTAssertNil(state.typeText("1", enabled: false))
        XCTAssertNil(state.typeText("12"))
        XCTAssertNil(state.typeText("a"))
        XCTAssertEqual(state.time, LoomTimeValue(hours: 9, minutes: 5))
        XCTAssertEqual(state.typeText("1"), LoomTimeValue(hours: 1, minutes: 5))
        XCTAssertEqual(state.typeText("7"), LoomTimeValue(hours: 17, minutes: 5))
        XCTAssertEqual(state.focusedField, 1)
        XCTAssertEqual(state.typeText("٤"), LoomTimeValue(hours: 17, minutes: 4))
    }

    func testFocusAndAccessibilityStepsObeyBusyAndEnabled() {
        var state = LoomTimePickerState()
        XCTAssertFalse(state.beginFocus(at: nil, enabled: false))
        XCTAssertNil(state.focusedField)
        XCTAssertTrue(state.beginFocus(at: nil, enabled: true))
        XCTAssertEqual(state.focusedField, 0)
        XCTAssertTrue(state.show(LoomTimeValue(hours: 23, minutes: 0)))
        XCTAssertNil(state.step(0, up: true, busy: true))
        XCTAssertNil(state.step(0, up: true, enabled: false))
        XCTAssertNil(state.setField(12, in: 0, busy: true))
        XCTAssertNil(state.setField(12, in: 0, enabled: false))
        XCTAssertEqual(state.time, LoomTimeValue(hours: 23, minutes: 0))
        XCTAssertEqual(state.step(0, up: true)?.hours, 0)
        XCTAssertEqual(state.time.hours, 0)
        XCTAssertEqual(state.step(1, up: false)?.minutes, 59)
        XCTAssertEqual(state.time.minutes, 59)
        XCTAssertEqual(state.setField(12, in: 0)?.hours, 12)
        XCTAssertEqual(state.time.hours, 12)
    }

    func testMinutesSitInTheMiddleOnlyWithSeconds() throws {
        let field = CGSize(width: 22, height: 21), colon = CGSize(width: 4, height: 17), size = CGSize(width: 120, height: 30)
        let short = try XCTUnwrap(LoomTimePickerLayout(size: size, fields: [field, field], separator: colon))
        XCTAssertEqual(short.fields, [CGRect(x: 37, y: 5, width: 22, height: 21), CGRect(x: 68, y: 5, width: 22, height: 21)])
        XCTAssertEqual(short.separators[0], CGRect(x: 62, y: 7, width: 4, height: 17))
        let long = try XCTUnwrap(LoomTimePickerLayout(size: size, fields: [field, field, field], separator: colon))
        XCTAssertEqual(long.fields.map(\.minX), [18, 49, 80])
        XCTAssertEqual(long.separators.map(\.minX), [43, 74])
        XCTAssertEqual(long.field(at: CGPoint(x: 80, y: 10)), 2)
        XCTAssertNil(long.field(at: CGPoint(x: 45, y: 10)))
        XCTAssertNil(LoomTimePickerLayout(size: size, fields: [], separator: colon))
    }
}
