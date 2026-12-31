import XCTest
@testable import LoomUI

final class RaisedLifecycleTests: XCTestCase {
    func testAUsedPlaneStaysWithoutLookingAtItsContent() {
        var asked = false
        func empty() -> Bool {
            asked = true
            return true
        }
        XCTAssertEqual(LoomRaisedPrune(used: true, empty: empty(), delay: 0, tries: 20), .keep)
        XCTAssertFalse(asked)
        XCTAssertEqual(LoomRaisedPrune(used: false, empty: empty(), delay: 0, tries: 0), .remove)
        XCTAssertTrue(asked)
    }

    func testAPlaneWithLeavingContentIsCheckedAFixedNumberOfTimes() {
        XCTAssertEqual(LoomRaisedPrune(used: false, empty: false, delay: 0.25, tries: 20), .retry(after: 0.3, tries: 19))
        var checks = 0
        var tries = LoomRaisedPrune.tries
        while case let .retry(_, left) = LoomRaisedPrune(used: false, empty: false, delay: LoomRaisedPrune.retryDelay, tries: tries) {
            checks += 1
            tries = left
        }
        XCTAssertEqual(checks, 20)
    }
}
