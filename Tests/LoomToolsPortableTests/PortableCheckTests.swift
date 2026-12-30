import Foundation
@testable import LoomTools
import XCTest

final class PortableCheckTests: XCTestCase {
    func testScreenWorkersKeepTheOrderAndRunEveryItemOnce() {
        for count in [0, 1, 2, 7, 500] {
            for workers in [0, 1, 2, 6, 64] {
                XCTAssertEqual(LoomScreenWorkers.map(Array(0..<count), workers: workers) { $0 * 3 }, (0..<count).map { $0 * 3 })
            }
        }
        XCTAssertGreaterThanOrEqual(LoomScreenWorkers.available, 1)
        XCTAssertLessThanOrEqual(LoomScreenWorkers.available, LoomScreenWorkers.limit)
    }
}
