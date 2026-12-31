import LoomApp; import LoomCore
@testable import LoomUI
import XCTest

final class PortableImageCacheTests: XCTestCase {
    func testMissingImageIsDifferentFromAnExpiredOrMismatchedOwner() {
        let cache = LoomImageCache<String>(byteLimit: 64, countLimit: 2)
        let other = NSObject()
        do {
            let owner = NSObject()
            cache.reserve("mask", bytes: 16, owner: owner)
            XCTAssertEqual(cache.bytes, 16)
            XCTAssertTrue(cache.get("mask", owner: other) == nil)
            guard case .some(.none) = cache.get("mask", owner: owner) else { return XCTFail("Expected a cached miss") }
        }
        XCTAssertTrue(cache.get("mask") == nil)
        cache.removeOrphans()
        XCTAssertEqual(cache.bytes, 0)
        XCTAssertEqual(cache.count, 0)
    }

    func testSelectiveRemovalAfterManyEvictionsKeepsTheNewInsertionOrder() {
        let cache = LoomImageCache<Int>(byteLimit: 64, countLimit: 3)
        for key in 0..<600 { cache.set(key, nil) }
        XCTAssertEqual(cache.keys.sorted(), [597, 598, 599])
        cache.remove { $0 == 597 }
        cache.set(597, nil)
        cache.set(600, nil)
        XCTAssertEqual(cache.keys.sorted(), [597, 599, 600])
        cache.removeAll()
        XCTAssertEqual(cache.count, 0)
        XCTAssertEqual(cache.bytes, 0)
    }

    #if !canImport(CoreGraphics)
    func testStrideCountsTowardEvictionAndReplacementKeepsInsertionOrder() throws {
        let padded = try XCTUnwrap(LoomPixelImage(width: 1, height: 2, bytesPerRow: 8, pixels: [UInt8](repeating: 0, count: 16)))
        let cache = LoomImageCache<Int>(byteLimit: 24, countLimit: 3)
        cache.set(1, padded)
        cache.set(2, nil)
        cache.set(1, padded)
        cache.set(3, padded)
        XCTAssertEqual(cache.bytes, 16)
        XCTAssertEqual(cache.keys.sorted(), [2, 3])
        XCTAssertTrue((cache.get(3) ?? nil) === padded)
        cache.remove { $0 == 3 }
        XCTAssertEqual(cache.bytes, 0)
        XCTAssertEqual(cache.keys, [2])
    }
    #endif
}
