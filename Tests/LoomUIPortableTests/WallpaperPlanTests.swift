import LoomApp; import LoomCore
@_spi(LoomDesktop) import LoomUI
import XCTest

final class WallpaperPlanTests: XCTestCase {
    private let red = LoomTheme.rgb(0xff0000), blue = LoomTheme.rgb(0x0000ff)

    func testWallpapersAreEqualOnlyWhenEveryPartIsEqual() throws {
        let first = try image(), second = try image(), size = CGSize(width: 10, height: 20)
        func pattern(_ image: LoomPixelImage, _ size: CGSize, _ color: LoomColor, _ intensity: CGFloat, _ rotation: CGFloat) -> LoomWallpaperMode {
            .pattern(image, size: size, colors: [color], intensity: intensity, rotation: rotation)
        }
        let modes: [LoomWallpaperMode] = [.color(red), .color(blue), .gradient([red], rotation: 0), .gradient([blue], rotation: 0), .gradient([red], rotation: 90),
                                          pattern(first, size, red, 50, 0), pattern(second, size, red, 50, 0), pattern(first, .zero, red, 50, 0),
                                          pattern(first, size, blue, 50, 0), pattern(first, size, red, 60, 0), pattern(first, size, red, 50, 90)]
        for (row, one) in modes.enumerated() {
            for (column, other) in modes.enumerated() { XCTAssertEqual(one == other, row == column, "\(row) \(column)") }
        }
    }

    func testTheProviderGoesBeforeTheStoredWallpaper() {
        var theme = LoomTheme.light
        (theme.wallpaper, theme.wallpaperPhase) = (.color(red), 1)
        XCTAssertEqual(theme.currentWallpaper.mode, .color(red))
        XCTAssertEqual(theme.currentWallpaper.phase, 1)
        theme.wallpaperProvider = { [blue] in (.color(blue), 2) }
        XCTAssertEqual(theme.currentWallpaper.mode, .color(blue))
        XCTAssertEqual(theme.currentWallpaper.phase, 2)
        theme.wallpaperProvider = { (nil, 2) }
        XCTAssertNil(theme.currentWallpaper.mode)
    }
}
