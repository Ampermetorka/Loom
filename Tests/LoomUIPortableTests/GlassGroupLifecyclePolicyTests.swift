import XCTest
@testable import LoomCore
@testable import LoomUI

final class GlassGroupLifecyclePolicyTests: XCTestCase {
    private typealias Policy = GlassGroupLifecyclePolicy

    func testSpacingChangesAndLastBlendingGroup() {
        func update(_ old: CGFloat?, _ next: CGFloat, factory: Bool = true, host: Bool = true) -> Policy.Update {
            Policy.Update(existing: old, spacing: next, hasFactory: factory, hasHost: host)
        }
        XCTAssertFalse(update(nil, 4).recycle)
        XCTAssertFalse(update(4, 4).recycle)
        XCTAssertTrue(update(0, 4).hostChanged)
        XCTAssertTrue(update(4, 0).hostChanged)
        XCTAssertTrue(update(4, -1).hostChanged)
        XCTAssertFalse(update(0, 4, host: false).hostChanged)
        XCTAssertTrue(update(0, 4, host: false).recycle)
        XCTAssertFalse(update(4, 4, factory: false).enabled)
        var count = 1
        Policy.register(blends: true, count: &count)
        XCTAssertFalse(Policy.unregister(blends: true, count: &count))
        XCTAssertFalse(Policy.unregister(blends: false, count: &count))
        XCTAssertTrue(Policy.unregister(blends: true, count: &count))
    }

    func testReorderUpdatesMemberOrder() {
        final class TestGroup: GlassLifecycleGroup {
            let blends = true
            var membershipDirty = false
        }
        final class TestMember: GlassLifecycleMember {
            var placed = CGRect.zero
            var size = CGSize.zero
            var generation = 1
            var placementPressScale: CGFloat = 2
        }
        final class Tier: GlassLifecycleTier {
            var owner: TestGroup? = TestGroup()
            var members = [TestMember]()
        }
        let tier = Tier(), a = TestMember(), c = TestMember()
        tier.members = [a, c]
        tier.reorder([c, a]) { $0.elementsEqual([c, a], by: { $0 === $1 }) }
        XCTAssertTrue(tier.members.first === c)
    }
}
