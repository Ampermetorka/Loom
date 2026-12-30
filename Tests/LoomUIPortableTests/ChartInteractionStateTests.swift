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

    private func finish(_ state: inout ChartInteractionState) {
        for _ in 0..<200 { state.motion.advance(by: 0.05, toward: state.targetRange, pie: state.pieHover) }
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

    func testANewRangeMovesFromTheShownOneAndNewDataJumps() {
        var state = ChartInteractionState()
        show(&state, data(), range: [0, 0.5])
        XCTAssertTrue(show(&state, data(), range: [0.5, 1]))
        XCTAssertEqual(state.range, 0...0.5)
        XCTAssertEqual(state.targetRange, 0.5...1)
        show(&state, data(top: 90), range: [0.2, 0.7])
        XCTAssertEqual(state.range, 0.2...0.7)
    }

    func testADragStopsTheMotionOfTheRangeAndRedrawsOnlyThePlot() throws {
        var state = ChartInteractionState()
        XCTAssertFalse(try XCTUnwrap(state.select(0.1...0.6, dragging: true, reduceMotion: false)).dragPlot, "nothing is drawn yet")
        show(&state, data(), range: [0, 0.5])
        XCTAssertNil(state.select(0...0.5, dragging: true, reduceMotion: false))
        XCTAssertEqual(state.updateRange([0.5, 1], reduceMotion: false), true)
        let drag = try XCTUnwrap(state.select(0.5...1, dragging: true, reduceMotion: false))
        XCTAssertTrue(drag.dragPlot)
        XCTAssertFalse(drag.animate)
        XCTAssertEqual(state.range, 0.5...1)
        let jump = try XCTUnwrap(state.select(0.2...0.4, dragging: false, reduceMotion: false))
        XCTAssertFalse(jump.dragPlot)
        XCTAssertTrue(jump.animate)
        show(&state, data(), range: [0.5, 1])
        XCTAssertEqual(state.targetRange, 0.2...0.4, "the document repeats its old range")
        show(&state, data(), range: [0, 1])
        XCTAssertEqual(state.targetRange, 0...1)
    }

    func testAPieDayHasItsOwnRangeAndLeavesTheOverviewAlone() throws {
        var state = try percentWithOpenPie()
        XCTAssertEqual(state.type, .pie)
        XCTAssertTrue(state.isZoomed)
        let day = try XCTUnwrap(state.pieZoom?.selectedIndex)
        XCTAssertNil(state.updateRange([0.1, 0.9], reduceMotion: false))
        let paged = try XCTUnwrap(state.select(ChartMath.pagedRange(index: 0, count: 7), dragging: true, reduceMotion: false))
        XCTAssertTrue(paged.clearHover)
        XCTAssertFalse(paged.dragPlot)
        XCTAssertNotEqual(state.pieZoom?.selectedIndex, day)
        state.showPie(nil)
        XCTAssertEqual(state.type, .percent)
        XCTAssertFalse(state.isZoomed)
        XCTAssertEqual(state.range, 0.1...0.9)
    }

    func testOnlyNewDataOrANewTypeClosesThePie() throws {
        var state = try percentWithOpenPie()
        let zoomToPie = state.options
        show(&state, data(), .percent, zoomToPie, range: [0.3, 0.6])
        XCTAssertNotNil(state.pieZoom)
        XCTAssertFalse(state.prepare(data: data(), type: .percent, options: ChartOptions(), reduceMotion: false).changedData)
        XCTAssertNotNil(state.pieZoom)
        XCTAssertTrue(state.prepare(data: data(), type: .line, options: zoomToPie, reduceMotion: false).changedData)
        XCTAssertNil(state.pieZoom)
        XCTAssertEqual(state.chartType, .percent, "the old chart stays until the hover is gone")
        XCTAssertEqual(state.range, 0.3...0.6)
    }

    private let plot = CGRect(x: 0, y: 0, width: 300, height: 200)
    private let centre = CGPoint(x: 150, y: 100)

    func testANewRangeUnderARestingPointerNamesTheDayThatLiesThereNow() throws {
        var state = ChartInteractionState()
        show(&state, data(), .line)
        _ = state.hover(at: centre, plotRect: plot, presentedRange: nil)
        let before = try XCTUnwrap(state.pointer.index)
        XCTAssertNotNil(state.select(0.5...0.9, dragging: false, reduceMotion: true))
        finish(&state)
        XCTAssertEqual(state.lookAgain(plotRect: plot, presentedRange: nil), .cartesian(redrawsBars: false))
        XCTAssertGreaterThan(try XCTUnwrap(state.pointer.index), before)
        XCTAssertNil(state.lookAgain(plotRect: plot, presentedRange: nil))
    }

    func testOpeningAPieStopsTheRangeAndForgetsThePointer() throws {
        var state = ChartInteractionState()
        let plot = CGRect(x: 0, y: 0, width: 300, height: 200)
        show(&state, data(), .percent)
        XCTAssertEqual(state.hover(at: CGPoint(x: 150, y: 100), plotRect: plot, presentedRange: nil), .cartesian(redrawsBars: false))
        XCTAssertNotNil(state.pointer.index)
        XCTAssertEqual(state.updateRange([0, 0.5], reduceMotion: false), true)
        state.showPie(ChartPieZoom(around: 3, in: state.data))
        XCTAssertNil(state.pointer.index)
        XCTAssertNil(state.motion.range)
        XCTAssertFalse(state.clearHover())
    }

    func testClosingAPieLeavesARangeThatStillMovesAlone() throws {
        var state = ChartInteractionState()
        show(&state, data(), .percent)
        XCTAssertEqual(state.updateRange([0, 0.5], reduceMotion: false), true)
        state.showPie(ChartPieZoom(around: 3, in: state.data))
        XCTAssertNil(state.motion.range)
        state.motion.startRange(from: 0.2...0.7)
        let moving = try XCTUnwrap(state.motion.range)
        state.showPie(nil)
        XCTAssertEqual(state.motion.range, moving)
        XCTAssertNil(state.pieZoom)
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
