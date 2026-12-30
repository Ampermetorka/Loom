import Foundation
import LoomCore
import XCTest

final class ChartZoomTests: XCTestCase {
    private let button = CGRect(x: 12, y: 7, width: 75, height: 26)

    private func options(_ change: (inout ChartOptions) -> Void = { _ in }) -> ChartOptions {
        var options = ChartOptions()
        change(&options)
        return options
    }

    func testZoomOutButtonAcceptsClicksSixPointsAroundIt() {
        let zoomed = options { $0.zoomed = true }
        func click(_ x: CGFloat, _ y: CGFloat) -> ChartClick {
            ChartClick.onZoomOutButton(at: CGPoint(x: x, y: y), button: button, options: zoomed, showsPie: false)
        }
        XCTAssertEqual(click(6, 1), .zoomOut)
        XCTAssertEqual(click(92.5, 38.5), .zoomOut)
        XCTAssertEqual(click(5.5, 20), .none)
        XCTAssertEqual(click(93, 20), .none)
    }
}
