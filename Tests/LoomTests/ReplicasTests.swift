import LoomCore
import XCTest

final class ReplicasTests: XCTestCase {
    func testTrustLimits() {
        XCTAssertEqual(LoomReplicas.limit(.app), 1000)
        XCTAssertEqual(LoomReplicas.limit(.untrusted), 64)
    }
}
