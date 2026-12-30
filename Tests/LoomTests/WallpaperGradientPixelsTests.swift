import XCTest
@testable import LoomCore

final class WallpaperGradientPixelsTests: XCTestCase {
    func testTheCanvasIsTheScreenOrABoundedSize() {
        let screen = CGSize(width: 800, height: 600)
        XCTAssertEqual(LoomWallpaperLayout.canvas("screen", screen: screen), screen)
        XCTAssertEqual(LoomWallpaperLayout.canvas(.list([.int(300), .double(20_000)]), screen: screen), CGSize(width: 300, height: 16384))
        for value in [nil, .null, "view", .list([.int(300)]), .list([.int(0), .int(10)])] as [Value?] {
            XCTAssertNil(LoomWallpaperLayout.canvas(value, screen: screen))
        }
    }
}
