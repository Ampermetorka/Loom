import LoomCore
import XCTest
@testable import LoomUI

final class KeyframeSamplesTests: XCTestCase {
    func testARevealCountsCharactersInAtMostAFewHundredSteps() {
        XCTAssertEqual(LoomRevealSteps.counts(from: 0, to: 4, total: 10), [0, 1, 2, 3, 4])
        XCTAssertEqual(LoomRevealSteps.counts(from: 12, to: 7.6, total: 10), [10, 9, 8])
        XCTAssertEqual(LoomRevealSteps.counts(from: nil, to: -3, total: 10), [0])
        let long = LoomRevealSteps.counts(from: 0, to: 2000, total: 1000)
        XCTAssertEqual(long[1], 3)
        XCTAssertEqual(long.last, 1000)
        XCTAssertEqual(long.count, 335)
    }
}
