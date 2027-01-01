import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollContainerPolicyTests: XCTestCase {
    func testARaisedHostNeedsAnAttachedVerticalScroll() {
        typealias Policy = LoomMediaScrollContainerPolicy
        XCTAssertTrue(Policy.allowsRaisedHost(isVerticalScroll: true, attached: true, mediaFollowsScroll: false, hostedViewsFollowScroll: true))
        XCTAssertFalse(Policy.allowsRaisedHost(isVerticalScroll: true, attached: false, mediaFollowsScroll: true, hostedViewsFollowScroll: true))
    }
}
