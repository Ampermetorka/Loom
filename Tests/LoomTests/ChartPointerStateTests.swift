import Foundation
@testable import LoomCore
import XCTest

final class ChartPointerStateTests: XCTestCase {
    private let data = ChartData(x: [0, 10, 20, 30, 40], series: [
        ChartSeries(id: "a", name: "A", color: nil, darkColor: nil, values: [1, 2, 3, 4, 5])
    ])
    private let plot = CGRect(x: 20, y: 30, width: 100, height: 60)

    func testCartesianHoverFollowsPresentedRangeExceptForBars() {
        let point = CGPoint(x: plot.midX, y: plot.midY)
        for type in [ChartType.line, .bars, .stackedBars] {
            var pointer = ChartPointerState()
            let redrawsBars = type != .line
            func move(_ point: CGPoint?) -> ChartPointerState.HoverUpdate {
                pointer.move(at: point, plotRect: plot, type: type, data: data, options: ChartOptions(), pieSlices: [],
                             presentedRange: 0.5...1, effectiveRange: 0...1)
            }
            XCTAssertEqual(move(point), .cartesian(redrawsBars: redrawsBars))
            XCTAssertEqual(pointer.index, redrawsBars ? 2 : 3)
            XCTAssertEqual(move(point), .unchanged)
            XCTAssertEqual(move(CGPoint(x: plot.minX - 9, y: plot.midY)), .cleared)
            XCTAssertNil(pointer.index)
            XCTAssertEqual(move(nil), .unchanged)
        }
    }
}
