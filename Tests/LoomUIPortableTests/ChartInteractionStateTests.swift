import LoomCore
@testable import LoomUI
import XCTest

final class ChartInteractionStateTests: XCTestCase {
    private func data(_ ids: [String] = ["a", "b"], count: Int = 10, top: Double = 100) -> ChartData {
        ChartData(x: (0..<count).map(Double.init), series: ids.enumerated().map { index, id in
            ChartSeries(id: id, name: id, color: nil, darkColor: nil, values: (0..<count).map { Double($0 + 1) * top / Double(count * (index + 1)) })
        })
    }

    private func options(_ edit: (inout ChartOptions) -> Void = { _ in }) -> ChartOptions {
        var options = ChartOptions()
        edit(&options)
        return options
    }

    @discardableResult
    private func show(_ state: inout ChartInteractionState, _ data: ChartData, _ type: ChartType = .line, _ options: ChartOptions = ChartOptions(),
                      range: Value = .null, visible: Value = .null, still: Bool = false) -> Bool {
        let change = state.prepare(data: data, type: type, options: options, reduceMotion: still)
        state.configure(change, data: data, type: type, options: options, range: range, visible: visible)
        let moves = state.aim(plotHeight: 200, animate: change.animate)
        state.markRendered()
        return moves
    }

    private func percentWithOpenPie() throws -> ChartInteractionState {
        var state = ChartInteractionState()
        show(&state, data(), .percent, options { $0.zoomToPie = true }, range: [0.2, 0.8])
        guard case let .openPie(zoom) = ChartClick.onPlot(index: 5, data: state.data, type: state.type, options: state.options) else {
            throw XCTSkip("the click opens no pie")
        }
        state.showPie(zoom)
        return state
    }

    func testAPieThatIsGoneTakesItsPoppedSliceAlong() throws {
        var state = try percentWithOpenPie()
        XCTAssertFalse(state.aim(plotHeight: 200, animate: false))
        let count = state.cutPie().count
        XCTAssertFalse(state.popSlice(ChartMotion.PieHover(sliceCount: count, slice: 1), reduceMotion: true))
        XCTAssertEqual(state.motion.piePop, [0, 1])
        state.dropPie()
        XCTAssertFalse(state.aim(plotHeight: 200, animate: true))
        XCTAssertEqual(state.cutPie().count, count)
        XCTAssertEqual(state.motion.piePop, [0, 0])
    }
}
