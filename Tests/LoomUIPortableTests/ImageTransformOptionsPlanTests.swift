import XCTest
import LoomGeometry
@testable import LoomUI

final class ImageTransformOptionsPlanTests: XCTestCase {
    func testClampedSizes() {
        XCTAssertEqual(LoomImageTransformOptionsPlan.clampedSize(CGSize(width: 10, height: 20), topLeft: 8, topRight: 6), CGSize(width: 14, height: 20))
        XCTAssertEqual(LoomImageTransformOptionsPlan.drawingSize(boundingSize: CGSize(width: 0, height: 32)), CGSize(width: 1, height: 32))
    }

    func testPixelBufferValidation() {
        XCTAssertTrue(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 64, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 0, dataCount: 64, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 63, height: 4))
        XCTAssertFalse(LoomImageTransformOptionsPlan.hasValidPixelBuffer(bytesPerRow: 16, dataCount: 64, height: -1))
    }
}
