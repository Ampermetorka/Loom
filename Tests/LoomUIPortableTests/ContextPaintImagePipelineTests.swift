import Foundation
import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class ContextPaintImagePipelineTests: XCTestCase {
    private func solidImage(width: Int, height: Int) throws -> LoomPixelImage {
        var drawing = LoomPictureDrawing(size: CGSize(width: CGFloat(width), height: CGFloat(height)), space: LoomRasterSpace.sRGB)
        drawing.fill(drawing.bounds, LoomColor.loomSRGB(red: 1, green: 0, blue: 0, alpha: 1))
        return try XCTUnwrap(drawing.image())
    }

    func testContextTextCalibratedPreservesFlagAndCopiesImmutably() {
        let font = LoomTheme.light.font(FontSpec(size: 13))
        let label = LoomCoreTextBackend.Label("Hello", font: font)
        let atPoint = LoomContextText(label, at: CGPoint(x: 4, y: 8))
        let inRect = LoomContextText(label, in: CGRect(x: 0, y: 0, width: 40, height: 20))
        XCTAssertFalse(atPoint.calibrated)
        XCTAssertFalse(inRect.calibrated)
        let calibratedPoint = atPoint.calibrated()
        let calibratedRect = inRect.calibrated(true)
        XCTAssertFalse(atPoint.calibrated)
        XCTAssertTrue(calibratedPoint.calibrated)
        XCTAssertTrue(calibratedRect.calibrated)
        XCTAssertFalse(calibratedPoint.calibrated(false).calibrated)
    }

    func testContextInkRenderPixelsValidatesScaleBoundsAndPrevious() throws {
        let valid = CGRect(x: 0, y: 0, width: 10, height: 6)
        let pixels = try XCTUnwrap(LoomContextInk.renderPixels(in: valid, scale: 2, over: nil))
        XCTAssertEqual(pixels.width, 20)
        XCTAssertEqual(pixels.height, 12)
        XCTAssertNil(LoomContextInk.renderPixels(in: valid, scale: 0, over: nil))
        XCTAssertNil(LoomContextInk.renderPixels(in: valid, scale: -2, over: nil))
        XCTAssertNil(LoomContextInk.renderPixels(in: CGRect(x: CGFloat.nan, y: 0, width: 10, height: 6), scale: 1, over: nil))
        XCTAssertNil(LoomContextInk.renderPixels(in: CGRect(x: 0, y: 0, width: 1e9, height: 6), scale: 1, over: nil))
        let matching = try solidImage(width: 20, height: 12)
        let mismatched = try solidImage(width: 10, height: 12)
        XCTAssertNotNil(LoomContextInk.renderPixels(in: valid, scale: 2, over: matching))
        XCTAssertNil(LoomContextInk.renderPixels(in: valid, scale: 2, over: mismatched))
    }

    func testCopiedRowsCopiesAndFlipsPaddedBuffersAndRejectsInvalid() {
        let row0: [UInt8] = [1, 2, 3, 4, 99, 98]
        let row1: [UInt8] = [5, 6, 7, 8, 97, 96]
        let source = Data(row0 + row1)
        XCTAssertEqual(LoomImageTransform.copiedRows(from: source, bytesPerRow: 6, height: 2, flippingRows: false), source)
        XCTAssertEqual(LoomImageTransform.copiedRows(from: source, bytesPerRow: 6, height: 2, flippingRows: true), Data(row1 + row0))
        XCTAssertEqual(LoomImageTransform.copiedRows(from: source, bytesPerRow: 6, height: 0, flippingRows: true), Data())
        XCTAssertNil(LoomImageTransform.copiedRows(from: source, bytesPerRow: 8, height: 2, flippingRows: false))
        XCTAssertNil(LoomImageTransform.copiedRows(from: source, bytesPerRow: 0, height: 2, flippingRows: false))
        XCTAssertNil(LoomImageTransform.copiedRows(from: source, bytesPerRow: 6, height: -1, flippingRows: false))
    }

    func testApplyEffectsHandlesBlurCornersCombinedAndOversizedRadius() {
        let width = 12, height = 12, rowBytes = width * 4
        let solid = [UInt8](repeating: 255, count: rowBytes * height)
        var unchanged = solid
        LoomImageTransform.applyEffects(&unchanged, width: width, height: height, rowBytes: rowBytes, scale: 1, options: LoomImageOptions())
        XCTAssertEqual(unchanged, solid)

        var rounded = solid
        LoomImageTransform.applyEffects(&rounded, width: width, height: height, rowBytes: rowBytes, scale: 1, options: LoomImageOptions(radius: 4))
        XCTAssertEqual(rounded[3], 0)
        XCTAssertEqual(rounded[(6 * width + 6) * 4 + 3], 255)

        var combined = solid
        LoomImageTransform.applyEffects(&combined, width: width, height: height, rowBytes: rowBytes, scale: 1, options: LoomImageOptions(radius: 4, blur: 1))
        XCTAssertEqual(combined[3], 0)
        XCTAssertEqual(combined[(6 * width + 6) * 4 + 3], 255)

        var hugeRadius = solid
        LoomImageTransform.applyEffects(&hugeRadius, width: width, height: height, rowBytes: rowBytes, scale: 1, options: LoomImageOptions(radius: 1e9))
        XCTAssertEqual(hugeRadius, solid)
    }

    func testImageTransformApplyHandlesFastPathCombinedEffectsAndInvalidInputs() throws {
        let source = try solidImage(width: 16, height: 16)
        let target = CGSize(width: 12, height: 12)
        XCTAssertNil(LoomImageTransform.apply(source, size: target, scale: 0, options: LoomImageOptions()))
        XCTAssertNil(LoomImageTransform.apply(source, size: target, scale: -1, options: LoomImageOptions()))
        XCTAssertNil(LoomImageTransform.apply(source, size: .zero, scale: 1, options: LoomImageOptions()))

        let plain = try XCTUnwrap(LoomImageTransform.apply(source, size: target, scale: 2, options: LoomImageOptions()))
        XCTAssertEqual(plain.width, 24)
        XCTAssertEqual(plain.height, 24)

        let styled = try XCTUnwrap(LoomImageTransform.apply(source, size: target, scale: 1, options: LoomImageOptions(radius: 4, blur: 1)))
        XCTAssertEqual(styled.width, 12)
        XCTAssertEqual(styled.height, 12)
    }

    func testCachesPurgeClearsImagePipelineCaches() throws {
        LoomImagePipeline.purge()
        let pipeline = LoomImagePipeline()
        let image = try solidImage(width: 16, height: 16)
        pipeline.register("unit:", baking: { _, _, _, _, deliver in
            deliver(image, true)
            return nil
        })
        let done = expectation(description: "loaded")
        let request = pipeline.loadImage("unit:purge", size: CGSize(width: 16, height: 16), scale: 1, options: LoomImageOptions()) { loaded, _ in
            if loaded != nil { done.fulfill() }
        }
        wait(for: [done], timeout: 5)
        _ = request
        XCTAssertGreaterThan(LoomImagePipeline.cachedBytes, 0)
        let scoped = LoomScopedImageCache(countLimit: 32, byteLimit: 8 << 20, idleTimeout: 60, closedScopeGrace: 0)
        scoped.setImage(image, sampleBuffer: nil, forKey: 0)
        for id in 1...12 { scoped.setImage(try solidImage(width: 416, height: 208), sampleBuffer: nil, forKey: id) }
        XCTAssertEqual(scoped.residentCost, (16 * 16 + 12 * 416 * 208) * 4)
        LoomCaches.purge()
        XCTAssertEqual(scoped.residentCost, 16 * 16 * 4)
        XCTAssertTrue(scoped.image(forKey: 0)?.0 === image)
        XCTAssertEqual(LoomImagePipeline.cachedBytes, 0)
    }

    func testScopedImageCacheLifecycleWorksAcrossPlatforms() throws {
        var now: TimeInterval = 100
        let cache = LoomScopedImageCache(countLimit: 2, byteLimit: 64 << 20, idleTimeout: 60, closedScopeGrace: 0, volatileAfter: .infinity, sweepInterval: 3600, clock: { now })
        cache.setImage(try solidImage(width: 4, height: 4), sampleBuffer: nil, forKey: 1)
        now += 1
        cache.setImage(try solidImage(width: 4, height: 4), sampleBuffer: nil, forKey: 2)
        now += 1
        _ = cache.image(forKey: 1)
        now += 1
        cache.setImage(try solidImage(width: 4, height: 4), sampleBuffer: nil, forKey: 3)
        XCTAssertNotNil(cache.image(forKey: 1))
        XCTAssertNil(cache.image(forKey: 2))
        XCTAssertEqual(cache.count, 2)
        now += 61
        cache.sweep()
        XCTAssertEqual(cache.count, 0)
        cache.setImage(try solidImage(width: 4, height: 4), sampleBuffer: nil, forKey: 4)
        XCTAssertGreaterThanOrEqual(LoomScopedImageCache.removeUnusedFromAll(), 4 * 4 * 4)
        XCTAssertEqual(cache.count, 0)
    }
}
