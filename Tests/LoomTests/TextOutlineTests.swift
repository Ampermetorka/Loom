import LoomGeometry
import XCTest
@testable import LoomCore

final class TextOutlineTests: XCTestCase {
    func testGlyphPositionsAreCentredOnTheFullAdvanceAndFlippedAtTheBaseline() {
        let transform = LoomTextMeasure.outlineTransform(at: CGPoint(x: 4.25, y: -1.5), advance: 17.5)
        XCTAssertEqual(CGPoint.zero.applying(transform), CGPoint(x: -4.5, y: 1.5))
        XCTAssertEqual(CGPoint(x: 2, y: 7).applying(transform), CGPoint(x: -2.5, y: -5.5))
    }
}
