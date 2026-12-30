import Foundation
@testable import LoomUI
import XCTest

final class ScopedImageCacheModelTests: XCTestCase {
    func testTheVolatileLimitDefaultsToFourTimesTheByteLimit() {
        func limit(_ volatileBytes: Int?) -> Int {
            LoomScopedImagePolicy(countLimit: 2, byteLimit: 100, volatileByteLimit: volatileBytes, idleTimeout: 60, closedScopeGrace: 15, volatileAfter: 30, sweepInterval: 5).volatileByteLimit
        }
        XCTAssertEqual(limit(nil), 400)
        XCTAssertEqual(limit(7), 7)
    }

    func testSmallPicturesShareARegionUntilItIsFull() {
        XCTAssertEqual(LoomImageRegions.pack([], limit: 10), [])
        XCTAssertEqual(LoomImageRegions.pack([4, 6], limit: 10), [0..<2])
        XCTAssertEqual(LoomImageRegions.pack([4, 6, 1], limit: 10), [0..<2, 2..<3])
        XCTAssertEqual(LoomImageRegions.pack([4, 7, 3, 1], limit: 10), [0..<1, 1..<3, 3..<4])
        XCTAssertEqual(LoomImageRegions.pack([20, 1, 20], limit: 10), [0..<1, 1..<2, 2..<3])
    }
}
