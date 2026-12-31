import Foundation
import XCTest
@testable import LoomCore

final class NumericBoundsHardeningTests: XCTestCase {
    func testFormatFileSizeHandlesNonFiniteInputSafely() {
        for size in [Double.infinity, .nan] { XCTAssertEqual(VM.call(.formatFileSize, [.double(size)], nil), .null) }
    }
}
