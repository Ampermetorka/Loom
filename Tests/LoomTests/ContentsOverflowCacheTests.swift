import XCTest
@testable import LoomGeometry

final class ContentsOverflowCacheTests: XCTestCase {
    private let bounds = CGRect(x: 0, y: 0, width: 40, height: 40)

    func testPlacementMatchesEveryGravity() {
        let size = CGSize(width: 20, height: 10)
        let box = CGRect(x: 0, y: 0, width: 40, height: 40)
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .resize, in: box), CGRect(x: 10, y: 15, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .center, in: box), CGRect(x: 10, y: 15, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .top, in: box), CGRect(x: 10, y: 30, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .bottom, in: box), CGRect(x: 10, y: 0, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .left, in: box), CGRect(x: 0, y: 15, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .right, in: box), CGRect(x: 20, y: 15, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .topLeft, in: box), CGRect(x: 0, y: 30, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .topRight, in: box), CGRect(x: 20, y: 30, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .bottomLeft, in: box), CGRect(x: 0, y: 0, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .bottomRight, in: box), CGRect(x: 20, y: 0, width: 20, height: 10))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .aspect, in: box), CGRect(x: 0, y: 10, width: 40, height: 20))
        XCTAssertEqual(LoomContentsOverflow.placed(size, gravity: .fill, in: box), CGRect(x: -20, y: 0, width: 80, height: 40))
    }
}
