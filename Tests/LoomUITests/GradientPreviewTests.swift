import XCTest
import AppKit
import LoomUI

final class GradientPreviewTests: XCTestCase {
    private func rgb(_ hex: UInt32) -> CGColor {
        NSColor(deviceRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255, blue: CGFloat(hex & 0xff) / 255, alpha: 1).cgColor
    }

    private func digest(_ image: CGImage) -> String {
        let data = (image.dataProvider?.data as Data?) ?? Data()
        var hash: UInt64 = 0xcbf29ce484222325
        let rowBytes = image.width * image.bitsPerPixel / 8
        for row in 0 ..< image.height {
            let start = row * image.bytesPerRow
            for byte in data[start ..< start + rowBytes] {
                hash = (hash ^ UInt64(byte)) &* 0x100000001b3
            }
        }
        return "\(image.width)x\(image.height) \(String(hash, radix: 16))"
    }

    func testPreviewPixelsStayTheSame() {
        let wallpaper = [rgb(0x7FA381), rgb(0xFFF5C5), rgb(0x336F55), rgb(0xFBE37D)]
        let theme = [rgb(0xdbddbb), rgb(0x6ba587), rgb(0xd5d88d), rgb(0x88b884)]
        XCTAssertEqual(digest(LoomWallpaperGradient.preview(size: CGSize(width: 32, height: 32), colors: wallpaper)), "32x32 e9c912b9c49d7172")
        XCTAssertEqual(digest(LoomWallpaperGradient.preview(size: CGSize(width: 50, height: 30), colors: theme)), "50x30 24c48b43f94faeb5")
        XCTAssertEqual(digest(LoomWallpaperGradient.preview(size: CGSize(width: 7, height: 13), colors: Array(wallpaper.prefix(3)))), "7x13 714b6f3fb61dbd59")
    }

    func testFlippedPreviewReversesRows() throws {
        let colors: [CGColor] = [.red, .green, .blue, .yellow]
        let size = CGSize(width: 7, height: 13)
        let original = LoomWallpaperGradient.preview(size: size, colors: colors)
        let flipped = LoomWallpaperGradient.preview(size: size, colors: colors, flipVertical: true)
        let a = try XCTUnwrap(original.dataProvider?.data as Data?)
        let b = try XCTUnwrap(flipped.dataProvider?.data as Data?)
        XCTAssertNotEqual(a, b)
        let stride = original.bytesPerRow
        for row in 0 ..< original.height {
            let start = row * stride
            let opposite = (original.height - row - 1) * stride
            XCTAssertEqual(a[start ..< start + stride], b[opposite ..< opposite + stride])
        }
    }
}
