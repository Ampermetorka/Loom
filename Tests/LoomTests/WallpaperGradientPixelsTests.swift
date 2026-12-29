import XCTest
@testable import LoomCore

final class WallpaperGradientPixelsTests: XCTestCase {
    private let colors: [[Float]] = [[0.5, 0.6, 0.5], [1, 0.96, 0.77], [0.2, 0.43, 0.33], [0.98, 0.89, 0.49]]

    func testTheCanvasIsTheScreenOrABoundedSize() {
        let screen = CGSize(width: 800, height: 600)
        XCTAssertEqual(LoomWallpaperLayout.canvas("screen", screen: screen), screen)
        XCTAssertEqual(LoomWallpaperLayout.canvas(.list([.int(300), .double(20_000)]), screen: screen), CGSize(width: 300, height: 16384))
        for value in [nil, .null, "view", .list([.int(300)]), .list([.int(0), .int(10)])] as [Value?] {
            XCTAssertNil(LoomWallpaperLayout.canvas(value, screen: screen))
        }
    }

    func testWallpaperMotionPaddedPixelsAndReduceMotion() throws {
        let motion = LoomWallpaperMotion(), size = CGSize(width: 240, height: 120)
        var cache: [LoomWallpaperMotion.PictureKey: LoomWallpaperMotion.Picture] = [:]
        let first = try XCTUnwrap(motion.picture(colors: colors, phase: 0, duration: 0.5, in: size, at: 0, cache: &cache))
        XCTAssertFalse(first.moving)
        XCTAssertEqual(cache.count, 1)
    }
}
