import XCTest
@testable import LoomCore
@testable import LoomUI

final class GlassTabInkTests: XCTestCase {
    func testOverlappingTabsMatchTheiOSBar() {
        let layout = LoomTabGroupLayout(size: CGSize(width: 360, height: 62), count: 5, scale: 4, overlap: 8.25)
        XCTAssertEqual(layout.itemFrames.map(\.midX), [42.5, 111.25, 180, 248.75, 317.5])
        XCTAssertEqual(layout.itemFrames.map(\.width), [77, 77, 77, 77, 77])
    }
}
