import LoomCore
@testable import LoomUI
import XCTest

final class WallpaperBackgroundTests: XCTestCase {
    private typealias Wallpaper = LoomWallpaperBackground

    private let chat = CGSize(width: 300, height: 200)

    func testPicturesFillOrFitInWholePoints() {
        XCTAssertEqual(Wallpaper.filling(chat, with: CGSize(width: 70, height: 30)), CGSize(width: 466, height: 200))
        XCTAssertEqual(Wallpaper.filling(chat, with: .zero), chat)
        XCTAssertEqual(Wallpaper.fitting(CGSize(width: 200, height: 100), in: CGSize(width: 32, height: 32)), CGSize(width: 32, height: 16))
        XCTAssertEqual(Wallpaper.fitting(CGSize(width: 0, height: 100), in: chat), .zero)
        XCTAssertEqual(Wallpaper.centered(CGSize(width: 101, height: 50), in: chat), CGRect(x: 99, y: 75, width: 101, height: 50))
        XCTAssertEqual(Wallpaper.centered(CGSize(width: 500, height: 500), in: chat), CGRect(x: -100, y: -150, width: 500, height: 500))
    }
}
