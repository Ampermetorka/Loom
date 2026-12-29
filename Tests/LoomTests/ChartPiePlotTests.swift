import XCTest
@testable import LoomCore

final class ChartPiePlotTests: XCTestCase {
    func testSmallSlicesHaveNoLabelAndLabelsAreCentered() {
        let sliver = ChartPieSlice(seriesIndex: 0, sum: 1, fraction: 0.01, startAngle: 0, endAngle: 0.06, percentText: "1%")
        XCTAssertNil(ChartPiePlot.pieces([sliver], size: CGSize(width: 100, height: 100), pops: []).first?.label)
        let label = ChartPiePlot.Label(text: "50%", fontSize: 12, center: CGPoint(x: 50, y: 20))
        XCTAssertEqual(label.origin(size: CGSize(width: 21, height: 15)), CGPoint(x: 39.5, y: 12.5))
    }
}
