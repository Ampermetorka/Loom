import XCTest
@testable import LoomCore

final class ChartPreviewStateTests: XCTestCase {
    private let area = CGRect(x: 16, y: 1, width: 200, height: 40)

    private func series(_ ids: [String], value: Double = 1) -> [ChartSeries] {
        ids.map { ChartSeries(id: $0, name: $0, color: nil, darkColor: nil, values: [value, 5]) }
    }

    @discardableResult
    private func configure(_ state: inout ChartPreviewState, ids: [String] = ["a", "b"], value: Double = 1, type: ChartType = .line,
                           options: ChartOptions = ChartOptions(), range: Value = .null, visible: Value = .null) -> Bool {
        state.configure(data: ChartData(x: [0, 1], series: series(ids, value: value)), type: type, options: options, range: range, visible: visible)
    }

    private func preview() -> ChartPreviewState {
        var state = ChartPreviewState()
        configure(&state)
        return state
    }

    func testNewDataStopsTheDragAndADoubleClickShowsEverything() {
        var state = preview()
        state.setInteractiveRange(0.2...0.6)
        XCTAssertNil(state.beginDrag(at: 96, in: area, clicks: 1))
        XCTAssertTrue(configure(&state, value: 4))
        XCTAssertNil(state.continueDrag(to: 116, in: area))
        state.setInteractiveRange(0.2...0.6)
        XCTAssertEqual(state.beginDrag(at: 96, in: area, clicks: 2), 0...1)
        XCTAssertEqual(state.range, 0...1)
        XCTAssertNil(state.continueDrag(to: 116, in: area))
    }

    func testPagesAndCursorsFollowThePieDay() {
        var state = preview()
        XCTAssertNil(state.selectAdjacentPage(1))
        state.setInteractiveRange(0.4...0.9)
        XCTAssertEqual(state.cursor(at: CGPoint(x: 96, y: 10), in: area), "resizeLeftRight")
        XCTAssertNil(state.cursor(at: CGPoint(x: 96, y: 60), in: area))
        state.showPie(ChartPieZoom(data: state.data, range: 0...0.5))
        XCTAssertEqual(state.range, 0...0.5)
        XCTAssertTrue(state.isPaged)
        XCTAssertEqual(state.selectAdjacentPage(1), 0.5...1)
        XCTAssertEqual(state.range, 0.5...1)
        XCTAssertNil(state.selectAdjacentPage(1))
        XCTAssertEqual(state.cursor(at: CGPoint(x: 210, y: 10), in: area), "openHand")
        XCTAssertEqual(state.cursor(at: CGPoint(x: 40, y: 10), in: area), "pointingHand")
    }
}
