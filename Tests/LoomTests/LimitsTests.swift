import XCTest
@testable import LoomCore

final class LimitsTests: XCTestCase {
    func testCoordinatesOfADocumentAreNumbersInsideTheLimit() {
        XCTAssertNil(Value.double(.nan).asCoordinate)
        XCTAssertNil(Value.string("nan").asCoordinate)
        XCTAssertNil(Value.null.asCoordinate)
        XCTAssertEqual(Value.double(.infinity).asCoordinate, 1e7)
        XCTAssertEqual(Value.string("-infinity").asCoordinate, -1e7)
        XCTAssertEqual(Value.double(1e300).asCoordinate, 1e7)
        XCTAssertEqual(Value.string("-3.5").asCoordinate, -3.5)
        XCTAssertEqual(Value.int(12).asCoordinate, 12)
    }

    func testBitmapLimits() {
        XCTAssertNil(LoomRuntimeLimits.bitmap(width: .nan, height: 10, scale: 2))
        XCTAssertNil(LoomRuntimeLimits.bitmap(width: .infinity, height: 10, scale: 2))
        XCTAssertNil(LoomRuntimeLimits.bitmap(width: 1e9, height: 1e9, scale: 2))
        XCTAssertNil(LoomRuntimeLimits.bitmap(width: 4000, height: 4000, scale: 2))
        XCTAssertNil(LoomRuntimeLimits.bitmap(width: 0.2, height: 10, scale: 1, rounding: .towardZero))
        XCTAssertEqual(LoomRuntimeLimits.bitmap(width: 10.5, height: 20, scale: 2).map { [$0.width, $0.height] }, [21, 40])
        XCTAssertEqual(LoomRuntimeLimits.bitmap(width: 10.6, height: 20, scale: 1, rounding: .towardZero).map { [$0.width, $0.height] }, [10, 20])
        XCTAssertEqual(LoomRuntimeLimits.bitmap(width: 0.2, height: 0.2, scale: 1).map { [$0.width, $0.height] }, [1, 1])
    }

    func testImageNamesArePlain() {
        for name in ["checkmark", "chevron.right", "icon.settingsPrivacy", "person.crop.circle.fill", "NSAdvanced"] {
            XCTAssertTrue(LoomRuntimeLimits.isPlainImageName(name), name)
        }
        for name in ["", "../x", "/etc/hosts", "a/b", "~/x", ".hidden", "a\\b", "x\ny", String(repeating: "a", count: 200)] {
            XCTAssertFalse(LoomRuntimeLimits.isPlainImageName(name), name)
        }
    }
}
