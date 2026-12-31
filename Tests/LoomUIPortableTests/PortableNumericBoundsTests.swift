import Foundation
import LoomGeometry
import XCTest
@testable import LoomCore
@testable import LoomUI

final class PortableNumericBoundsTests: XCTestCase {
    func testFieldLinesClampBeforeIntConversion() {
        XCTAssertEqual(LoomFieldLines.count(filling: .greatestFiniteMagnitude, lineHeight: 16, limit: 5), 5)
        XCTAssertEqual(LoomFieldLines.count(filling: .infinity, lineHeight: 16, limit: 5), 5)
        XCTAssertEqual(LoomFieldLines.count(filling: .nan, lineHeight: 16, limit: 5), 1)

    }

    func testVariableBlurClampsExtremeValues() {
        let dims = LoomVariableBlurPlan.pixelDimensions(maskHeight: 1e20, scale: 2)
        XCTAssertEqual(dims.width, 2)
        XCTAssertEqual(dims.height, 16384)
        let infDims = LoomVariableBlurPlan.pixelDimensions(maskHeight: .infinity, scale: .nan)
        XCTAssertEqual(infDims.width, 1)
        XCTAssertEqual(infDims.height, 1)
    }
}
