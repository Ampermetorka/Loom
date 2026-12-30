import CLoomBridge
import XCTest
import LoomCoreAnimation
@testable import LoomNavigation

final class NavigationLayoutTests: XCTestCase {
    func testLayoutTokensDriveBothSwipeAndTransitionAndRestoreDefaults() {
        defer { LoomNavigationStage.installLayoutTokens([:]) }
        let page = LoomPageMetrics().route
        func previous(_ delta: Double) -> Double { loom_stack_swipe(LoomStageGeometry(width: 600).input, page, page, .nan, delta).previous }
        LoomNavigationStage.installLayoutTokens(["navigationDepth": 4, "modalShadowRadius": 8])
        XCTAssertEqual(previous(200), -100)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 8)
        LoomNavigationStage.installLayoutTokens([:])
        XCTAssertEqual(previous(150), -150)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 20)
    }
}
