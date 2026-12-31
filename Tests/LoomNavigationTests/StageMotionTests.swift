import CLoomBridge
import Foundation
import LoomCoreAnimation
@testable import LoomNavigation
import XCTest

final class StageMotionTests: XCTestCase {
    func testRestingValueIsNotReadFromTheScreen() {
        var reads = 0
        func shown() -> Double? {
            reads += 1
            return 50
        }
        _ = LoomStageUpdate(from: 30, to: 80, running: false, shown: shown(), duration: 1, animated: true)
        XCTAssertEqual(reads, 0)
        _ = LoomStageUpdate(from: 30, to: 80, running: true, shown: shown(), duration: 1, animated: true)
        XCTAssertEqual(reads, 1)
    }
}
