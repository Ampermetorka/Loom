import XCTest
import CoreGraphics
@testable import LoomUI

final class IconColorSpaceTests: XCTestCase {
    private let p3 = CGColorSpace(name: CGColorSpace.displayP3)!

    override func tearDown() {
        setIconColorSpace(nil)
        super.tearDown()
    }

    private func icon(space: CGColorSpace = CGColorSpaceCreateDeviceRGB(), alpha: CGImageAlphaInfo = .premultipliedFirst) -> CGImage {
        let context = CGContext(data: nil, width: 24, height: 20, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: alpha.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
        context.clear(CGRect(x: 0, y: 0, width: 24, height: 20))
        context.setFillColor(CGColor(red: 0.95, green: 0.3, blue: 0.3, alpha: 1))
        context.fillEllipse(in: CGRect(x: 2.5, y: 2.5, width: 19, height: 15))
        context.setFillColor(CGColor(red: 0.2, green: 0.55, blue: 0.95, alpha: 0.5))
        context.fill(CGRect(x: 0, y: 0, width: 12, height: 20))
        return context.makeImage()!
    }

    private func pixels(_ image: CGImage, in space: CGColorSpace) -> [UInt8] {
        let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
        context.setBlendMode(.copy)
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return [UInt8](context.makeImage()!.dataProvider!.data! as Data)
    }

    func testWithoutIconColorSpaceTheImageIsReturnedAsIs() {
        let source = icon()
        XCTAssertTrue(displayIconImage(source) === source)
    }

    func testImageIsRedrawnInTheIconColorSpaceWithTheSamePixels() {
        setIconColorSpace(p3)
        let source = icon()
        let prepared = displayIconImage(source)
        XCTAssertFalse(prepared === source)
        XCTAssertTrue(CFEqual(prepared.colorSpace!, p3))
        XCTAssertEqual(pixels(prepared, in: p3), pixels(source, in: p3))
    }

    func testImageAlreadyInTheIconColorSpaceIsNotCopied() {
        setIconColorSpace(p3)
        let source = icon(space: p3)
        XCTAssertTrue(displayIconImage(source) === source)
    }

    func testDeviceImageIsRetaggedAsSRGBWithoutRedrawing() {
        let srgb = CGColorSpace(name: CGColorSpace.sRGB)!
        setIconColorSpace(srgb)
        let source = icon()
        let prepared = displayIconImage(source)
        XCTAssertTrue(CFEqual(prepared.colorSpace!, srgb))
        XCTAssertTrue(prepared.dataProvider === source.dataProvider)
    }

    func testNonRGBColorSpaceIsIgnored() {
        setIconColorSpace(CGColorSpaceCreateDeviceGray())
        let source = icon()
        XCTAssertTrue(displayIconImage(source) === source)
    }

    func testOpaqueImageStaysOpaque() {
        setIconColorSpace(p3)
        let source = icon(alpha: .noneSkipFirst)
        let prepared = displayIconImage(source)
        XCTAssertEqual(prepared.alphaInfo, .noneSkipFirst)
        XCTAssertEqual(pixels(prepared, in: p3), pixels(source, in: p3))
    }

    func testMappingPixelsHandsBGRARowsAndKeepsTheColorSpace() {
        let source = icon(space: p3)
        var seen: (Int, Int, Int) = (0, 0, 0)
        let mapped = LoomImageTransform.mappingPixels(source) { pixels, width, height, bytesPerRow in
            seen = (width, height, bytesPerRow)
            for row in 0 ..< height {
                for column in 0 ..< width {
                    pixels[row * bytesPerRow + column * 4] = 0
                }
            }
        }
        XCTAssertEqual(seen.0, 24)
        XCTAssertEqual(seen.1, 20)
        XCTAssertGreaterThanOrEqual(seen.2, 96)
        XCTAssertTrue(CFEqual(mapped.colorSpace!, p3))
        let out = pixels(mapped, in: p3)
        XCTAssertTrue(stride(from: 0, to: out.count, by: 4).allSatisfy { out[$0] == 0 })
        XCTAssertEqual(pixels(LoomImageTransform.mappingPixels(source) { _, _, _, _ in }, in: p3), pixels(source, in: p3))
    }
}
