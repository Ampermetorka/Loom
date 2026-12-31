import LoomCore
@testable import LoomUI
import XCTest

final class SurfaceValuesPolicyTests: XCTestCase {
    func testGlassFields() {
        let v = Value.record(["radius": .null, "cornerRadius": .int(6)])
        XCTAssertEqual(LoomSurfaceValues.field(v, "radius", "cornerRadius"), .null)
        XCTAssertEqual(LoomSurfaceValues.number(v, "radius", "cornerRadius", default: 1), 6)
    }

    func testBlendModeFilters() {
        XCTAssertEqual(LoomBlendMode.filter("multiplyBlendMode"), .named("multiplyBlendMode"))
        XCTAssertEqual(LoomBlendMode.filter("multiply"), .filter("CIMultiplyBlendMode"))
        XCTAssertEqual(LoomBlendMode.filter("sourceIn"), .filter("CISourceInCompositing"))
        XCTAssertNil(LoomBlendMode.filter("unknown"))
    }
}
