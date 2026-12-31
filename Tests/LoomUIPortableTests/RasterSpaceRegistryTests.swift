import XCTest
import LoomGeometry
@testable import LoomUI

final class RasterSpaceRegistryTests: XCTestCase {
    private final class MockSpace: Equatable {
        let tag: String
        init(_ tag: String) { self.tag = tag }
        static func == (lhs: MockSpace, rhs: MockSpace) -> Bool { lhs.tag == rhs.tag }
    }

    func testCanonicalRegistryDeduplicatesByIdentityAndEqualityWithCapacity() {
        let srgb = MockSpace("srgb")
        var registry = LoomRasterSpaceRegistry<MockSpace>(defaultSpace: srgb, capacity: 2)

        XCTAssertTrue(registry.canonical(nil, isRGB: true) === srgb)
        XCTAssertTrue(registry.canonical(MockSpace("cmyk"), isRGB: false) === srgb)

        let p3a = MockSpace("p3")
        let p3b = MockSpace("p3")
        XCTAssertTrue(registry.canonical(p3a, isRGB: true) === p3a)
        XCTAssertTrue(registry.canonical(p3b, isRGB: true) === p3a)
        XCTAssertEqual(registry.known.count, 2)

        let bt2020 = MockSpace("bt2020")
        XCTAssertTrue(registry.canonical(bt2020, isRGB: true) === bt2020)
        XCTAssertEqual(registry.known.count, 2)
        XCTAssertTrue(registry.known[0] === srgb)
        XCTAssertTrue(registry.known[1] === bt2020)
    }

    func testRasterSpacePlanBudgetDepthAndChromaticComponents() {
        XCTAssertTrue(LoomRasterSpacePlan.canSampleChromaticPixels(width: 1024, height: 1024))
        XCTAssertFalse(LoomRasterSpacePlan.canSampleChromaticPixels(width: 1025, height: 1024))
        XCTAssertFalse(LoomRasterSpacePlan.canSampleChromaticPixels(width: 0, height: 10))
        XCTAssertEqual(LoomRasterSpacePlan.chromaticRowBytes(width: 32), 128)

        XCTAssertFalse(LoomRasterSpacePlan.isChromaticComponents(nil))
        XCTAssertFalse(LoomRasterSpacePlan.isChromaticComponents([0.5, 0.5]))
        XCTAssertFalse(LoomRasterSpacePlan.isChromaticComponents([0.5, 0.5, 0.5, 1.0]))
        XCTAssertTrue(LoomRasterSpacePlan.isChromaticComponents([1.0, 0.1, 0.1, 1.0]))
    }
}
