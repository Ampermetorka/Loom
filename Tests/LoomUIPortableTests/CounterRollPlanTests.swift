import LoomCore
import XCTest
@testable import LoomUI

final class CounterRollPlanTests: XCTestCase {
    func testOnlySingleDigitsSwapInPlace() {
        func swapped(_ old: String, _ next: String) -> [Int]? { LoomCounterRuntimePlan.swappedDigits(from: LoomCounterText.segments(old, count: old), to: LoomCounterText.segments(next, count: next)) }
        XCTAssertEqual(swapped("1,234", "1,335"), [2, 4])
        XCTAssertNil(swapped("12", "12"))
        XCTAssertNil(swapped("99", "100"))
        XCTAssertNil(swapped("1,2", "1.2"))
        XCTAssertNil(swapped("1", "\u{0661}"))
    }
}
