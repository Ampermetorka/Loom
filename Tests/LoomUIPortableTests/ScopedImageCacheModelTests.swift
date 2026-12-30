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

}
