import XCTest
@testable import LoomUI

final class ImageBlurTests: XCTestCase {
    func testKernelSizeMatchesFormulaAndRejectsNonFinite() {
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: -5), 3)
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: 0), 3)
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: 1), 3)
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: 2), 5)
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: 4), 9)
        XCTAssertEqual(LoomImageBlur.kernelSize(radius: 10), 19)
        XCTAssertNil(LoomImageBlur.kernelSize(radius: .nan))
        XCTAssertNil(LoomImageBlur.kernelSize(radius: .infinity))
        XCTAssertNil(LoomImageBlur.kernelSize(radius: -.infinity))
    }
}
