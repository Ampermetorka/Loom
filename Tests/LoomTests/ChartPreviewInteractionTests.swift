import Foundation
import LoomCore
import XCTest

final class ChartPreviewInteractionTests: XCTestCase {
    private let area = CGRect(x: 16, y: 1, width: 100, height: 38)

    private func assertRange(_ actual: ClosedRange<Double>?, _ expected: ClosedRange<Double>, file: StaticString = #filePath, line: UInt = #line) {
        guard let actual else { XCTFail("Missing range", file: file, line: line); return }
        XCTAssertEqual(actual.lowerBound, expected.lowerBound, accuracy: 1e-10, file: file, line: line)
        XCTAssertEqual(actual.upperBound, expected.upperBound, accuracy: 1e-10, file: file, line: line)
    }

    func testPagedSelectionDoesNotResizeAndSnapsToPiePage() throws {
        let range = 0.25...0.5
        XCTAssertEqual(ChartPreviewInteraction.hit(at: 41, in: area, range: range, paged: true), .pan)
        let start = try XCTUnwrap(ChartPreviewInteraction.begin(at: 41, in: area, range: range, clicks: 2, paged: true, pageCount: 4))
        XCTAssertNil(start.range)
        let drag = try XCTUnwrap(start.drag)
        assertRange(ChartPreviewInteraction.continueDrag(drag, to: 66, in: area, range: range, minRange: 0.01, pageCount: 4), 0.5...0.75)
        XCTAssertNil(ChartPreviewInteraction.continueDrag(drag, to: 42, in: area, range: range, minRange: 0.01, pageCount: 4))
        let recenter = try XCTUnwrap(ChartPreviewInteraction.begin(at: 110, in: area, range: range, clicks: 1, paged: true, pageCount: 4))
        assertRange(recenter.range, 0.75...1)
        assertRange(ChartPreviewInteraction.adjacentPage(of: range, offset: -1, count: 4), 0...0.25)
        XCTAssertNil(ChartPreviewInteraction.adjacentPage(of: 0.75...1, offset: 1, count: 4))
        let unquantized = try XCTUnwrap(ChartPreviewInteraction.begin(at: 42, in: area, range: range, clicks: 2, paged: true, pageCount: nil))
        XCTAssertNil(unquantized.range)
    }
}
