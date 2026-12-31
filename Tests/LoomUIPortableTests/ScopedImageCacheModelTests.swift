import Foundation
import LoomApp
import LoomCore
@testable import LoomUI
import XCTest

final class ScopedImageCacheModelTests: XCTestCase {
    func testTheVolatileLimitDefaultsToFourTimesTheByteLimit() {
        func limit(_ volatileBytes: Int?) -> Int {
            LoomScopedImageCache(countLimit: 2, byteLimit: 100, volatileByteLimit: volatileBytes, idleTimeout: 60, closedScopeGrace: 15, volatileAfter: 30, sweepInterval: 5).volatileByteLimit
        }
        XCTAssertEqual(limit(nil), 400)
        XCTAssertEqual(limit(7), 7)
    }

    #if LOOM_PORTABLE
    func testScrollingPastFiveHundredPicturesBoundsStorageAndReleasesImages() throws {
        for (count, bytes) in [(5, 64), (4, 80)] {
            var now = 0.0
            let cache = LoomScopedImageCache(countLimit: count, byteLimit: bytes, idleTimeout: 60, closedScopeGrace: 0, clock: { now })
            weak var first: LoomPixelImage?
            weak var last: LoomPixelImage?
            for key in 0..<500 {
                now = Double(key)
                let pixels = [UInt8](repeating: UInt8(truncatingIfNeeded: key), count: 16)
                let image = try XCTUnwrap(LoomBitmap.image(pixels, width: 2, height: 2, bytesPerRow: 8, space: LoomRasterSpace.sRGB))
                cache.setImage(image, sampleBuffer: nil, forKey: key)
                let stored = try XCTUnwrap(cache.image(forKey: key)?.0)
                XCTAssertEqual(LoomBitmap.packedRows(stored), pixels)
                XCTAssertEqual(cache.residentCost, min(4, key + 1) * 16)
                if key == 0 { first = image }
                last = image
            }
            XCTAssertNil(first)
            XCTAssertNotNil(last)
            XCTAssertEqual(cache.count, 4)
            now += 60
            cache.sweep()
            XCTAssertNil(last)
            XCTAssertEqual(cache.cost, 0)
        }
    }

    func testRemovingAllClearsTheIndexAndReleasesPicturesAndSamples() throws {
        let cache = LoomScopedImageCache(countLimit: 2, byteLimit: 100, idleTimeout: 60, closedScopeGrace: 0)
        weak var held: LoomPixelImage?
        weak var sample: NSObject?
        do {
            let picture = try XCTUnwrap(LoomBitmap.image([0, 0, 0, 255], width: 1, height: 1, bytesPerRow: 4, space: LoomRasterSpace.sRGB))
            let buffer = NSObject()
            held = picture
            sample = buffer
            cache.setImage(picture, sampleBuffer: buffer, forKey: 1)
            cache.setImage(picture, sampleBuffer: nil, forKey: 2)
            XCTAssertTrue(cache.image(forKey: 1)?.1 === buffer)
            XCTAssertEqual(cache.removeUnused(), 0)
            withExtendedLifetime(picture) {}
        }
        XCTAssertEqual(cache.count, 2)
        XCTAssertNotNil(held)
        XCTAssertNotNil(sample)
        cache.removeAll()
        XCTAssertEqual(cache.count, 0)
        XCTAssertEqual(cache.cost, 0)
        XCTAssertNil(cache.image(forKey: 1))
        XCTAssertNil(cache.image(forKey: 2))
        XCTAssertNil(held)
        XCTAssertNil(sample)
        let image = try XCTUnwrap(LoomBitmap.image([1, 2, 3, 255], width: 1, height: 1, bytesPerRow: 4, space: LoomRasterSpace.sRGB))
        cache.setImage(image, sampleBuffer: nil, forKey: 1)
        XCTAssertTrue(cache.image(forKey: 1)?.0 === image)
    }

    func testOnlyTheLastOwnerCanReleaseAPictureOnMemoryPressure() throws {
        let cache = LoomScopedImageCache(countLimit: 2, byteLimit: 100, idleTimeout: 60, closedScopeGrace: 0)
        var held = LoomBitmap.image([0, 0, 0, 255], width: 1, height: 1, bytesPerRow: 4, space: LoomRasterSpace.sRGB)
        cache.setImage(try XCTUnwrap(held), sampleBuffer: nil, forKey: 1)
        XCTAssertEqual(cache.removeUnused(), 0)
        XCTAssertTrue(cache.image(forKey: 1)?.0 === held)
        held = nil
        XCTAssertEqual(cache.removeUnused(), 4)
        XCTAssertEqual(cache.removeUnused(), 0)
        XCTAssertNil(cache.image(forKey: 1))
    }
    #endif
}
