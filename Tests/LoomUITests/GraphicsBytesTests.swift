import XCTest
import AppKit
import LoomUI

final class GraphicsBytesTests: XCTestCase {
    func testPixelHelpersRejectShortOrInconsistentBuffers() {
        XCTAssertNil(LoomBitmap.image([], width: 1, height: 1, bytesPerRow: 64, space: deviceColorSpace))
        XCTAssertNil(LoomBitmap.image([UInt8](repeating: 0, count: 63), width: 1, height: 1, bytesPerRow: 64, space: deviceColorSpace))
        XCTAssertNil(LoomBitmap.image([UInt8](repeating: 0, count: 64), width: 0, height: 1, bytesPerRow: 64, space: deviceColorSpace))
        XCTAssertNil(LoomBitmap.image([UInt8](repeating: 0, count: 64), width: 17, height: 1, bytesPerRow: 64, space: deviceColorSpace))
        XCTAssertNil(LoomBitmap.image([UInt8](repeating: 0, count: 64), width: 1, height: Int.max / 2, bytesPerRow: 64, space: deviceColorSpace))
        let image = LoomBitmap.image([UInt8](repeating: 7, count: 200), width: 2, height: 3, bytesPerRow: 64, space: deviceColorSpace)
        XCTAssertEqual(image?.width, 2)
        XCTAssertEqual(image?.height, 3)
        XCTAssertEqual((image?.dataProvider?.data as Data?)?.count, 192)
    }

    func testGradientPreviewToleratesUnusualColorCounts() {
        XCTAssertEqual(LoomWallpaperGradient.preview(size: CGSize(width: 20, height: 20), colors: [.red, .green, .blue, .yellow, .white]).width, 20)
        XCTAssertEqual(LoomWallpaperGradient.preview(size: CGSize(width: 64, height: 64), colors: [.red]).width, 64)
        XCTAssertEqual(LoomWallpaperGradient.preview(size: CGSize(width: 4, height: 4), colors: []).width, 4)
    }

    func testImageCornersEquality() {
        let corners = LoomImageOptions(radius: 4)
        XCTAssertEqual(corners, LoomImageOptions(topLeft: 4, topRight: 4, bottomLeft: 4, bottomRight: 4))
        XCTAssertNotEqual(corners, LoomImageOptions(topLeft: 5, topRight: 4, bottomLeft: 4, bottomRight: 4))
        XCTAssertNotEqual(corners, LoomImageOptions(topLeft: 4, topRight: 5, bottomLeft: 4, bottomRight: 4))
        XCTAssertNotEqual(corners, LoomImageOptions(topLeft: 4, topRight: 4, bottomLeft: 5, bottomRight: 4))
    }
}
