@testable import LoomCore
import XCTest

final class SegmentSelectionTests: XCTestCase {
    private let values: [Double] = [-1, -0.5, 0, 1.9, 2, 3, 1e300, .infinity, -.infinity, .nan]

    func testExactIndexRejectsValuesOutsideTheTitles() {
        XCTAssertEqual(values.map { LoomSegmentSelection.exactIndex(of: $0, count: 3) }, [nil, 0, 0, 1, 2, nil, nil, nil, nil, nil])
        XCTAssertNil(LoomSegmentSelection.exactIndex(of: 0, count: 0))
    }

    func testNearestIndexClampsValuesToTheTitles() {
        XCTAssertEqual(values.map { LoomSegmentSelection.nearestIndex(of: $0, count: 3) }, [0, 0, 0, 1, 2, 2, 2, 2, 0, nil])
        XCTAssertNil(LoomSegmentSelection.nearestIndex(of: 0, count: 0))
    }

    func testAValueChoosesTheNearestTitleAndOnlySomeControlsMayChooseNone() {
        XCTAssertEqual(values.map { LoomSegmentSelection.index(of: $0, count: 3, overlapping: false) }, [nil, 0, 0, 1, 2, 2, 2, 2, 0, nil])
        XCTAssertEqual(values.map { LoomSegmentSelection.index(of: $0, count: 3, overlapping: true) }, [nil, 0, 0, 1, 2, nil, nil, nil, nil, nil])
        XCTAssertEqual(values.map { LoomSegmentSelection.allowsNone($0, overlapping: false) }, values.map { $0 == -1 })
        XCTAssertTrue(LoomSegmentSelection.allowsNone(1, overlapping: true))
    }
}
