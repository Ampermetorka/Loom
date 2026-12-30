import XCTest
import LoomCoreAnimation
@testable import LoomNavigation

final class NavigationLayoutTests: XCTestCase {
    func testLayoutTokensDriveBothSwipeAndTransitionAndRestoreDefaults() {
        defer { LoomNavigationStage.installLayoutTokens([:]) }
        LoomNavigationStage.installLayoutTokens(["navigationDepth": 4, "modalShadowRadius": 8])
        XCTAssertEqual(LoomNavigationStage.swipePosition(delta: 200, width: 600, activeX: 0, previousX: -150, fullSlide: false).previous, -100)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 8)
        LoomNavigationStage.installLayoutTokens([:])
        XCTAssertEqual(LoomNavigationStage.swipePosition(delta: 150, width: 600, activeX: 0, previousX: -200, fullSlide: false).previous, -150)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 20)
    }
}
