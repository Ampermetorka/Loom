import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollContainerPolicyTests: XCTestCase {
    func testFollowedFrameAndAttachment() {
        typealias Policy = LoomMediaScrollContainerPolicy
        let frame = CGRect(x: 2, y: 4, width: 10, height: 20)
        XCTAssertNil(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: frame))
        XCTAssertEqual(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: .zero), frame)
        XCTAssertTrue(Policy.allowsRaisedHost(isVerticalScroll: true, attached: true, mediaFollowsScroll: false, hostedViewsFollowScroll: true))
        XCTAssertFalse(Policy.allowsRaisedHost(isVerticalScroll: true, attached: false, mediaFollowsScroll: true, hostedViewsFollowScroll: true))
    }
}
