import LoomCore
import XCTest

final class PointerStateTests: XCTestCase {
    func testABackgroundIsClearedOnlyWhenItsColorsLeave() {
        XCTAssertTrue(LoomPointerTransformsPlan.shouldClearBackground(hadColors: true, hasColors: false))
        XCTAssertFalse(LoomPointerTransformsPlan.shouldClearBackground(hadColors: true, hasColors: true))
    }
}
