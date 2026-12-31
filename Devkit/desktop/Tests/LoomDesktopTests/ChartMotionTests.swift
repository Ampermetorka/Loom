@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class ChartMotionTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 400, height: 340) }
    private var now = 0.0
    override func setUp() { super.setUp(); prepareDesktopText() }

    private func open(_ type: String = "line", chart: String = "", bound: Bool = true, names: [String] = ["Joined", "Left"]) throws -> Screen {
        let days = (0..<11).map { "\(1_704_067_200 + $0 * 86_400).0" }.joined(separator: ", ")
        let series = names.enumerated().map { i, name in
            let values = (0..<11).map { "\((i == 0 ? 100 : 10) * ($0 + 1)).0" }.joined(separator: ", ")
            return "[\"id\": \"y\(i)\", \"name\": \"\(name)\", \"color\": \"#34C759\", \"values\": [\(values)]]"
        }
        let screen = try make("""
        state days = [\(days)]
        state series = [\(series.joined(separator: ", "))]
        state range = [0.0, 1.0]
        state visible = [\(names.indices.map { "\"y\($0)\"" }.joined(separator: ", "))]
        on narrow() { range = [0.0, 0.5] }
        on widen() { range = [0.0, 1.0] }
        on trim() { range = [0.0, 0.99995] }
        on raise() { series[1].values = [90.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0] }
        VStack(spacing: 0) {
            Chart(type: .\(type), series: series, x: days\(bound ? ", range: $range, visible: $visible" : "")\(chart)).height(250).fillWidth()
            ChartPreview(type: .\(type), series: series, x: days\(bound ? ", range: $range, visible: $visible" : "")).height(48).fillWidth()
            ChartLegend(series: series\(bound ? ", visible: $visible" : "")).fillWidth()
        }
        """, held: true)
        now = 0
        screen.frame(size, scale: 2, time: 0)
        return screen
    }

    private func run(_ screen: Screen, frames: Int) {
        for _ in 0..<frames { now += 1.0 / 60; screen.frame(size, scale: 2, time: now) }
    }

    typealias Plot = (isMoving: Bool, isPie: Bool, area: CGRect, target: ClosedRange<Double>, range: ClosedRange<Double>, left: ClosedRange<Double>, right: ClosedRange<Double>?, weights: [Double], piePop: [Double], leftTicks: [String], rightTicks: [String], paths: [[Double]], angles: [Double], tooltip: CGRect?)
    private func plot(_ screen: Screen, after frames: Int = 0) throws -> Plot {
        run(screen, frames: frames)
        return try Self.shown(screen)
    }

    static func shown(_ screen: Screen) throws -> Plot {
        var r = try XCTUnwrap(screen.hostedPage?.observe([.string("chart"), .int(0)]))
        func range() throws -> ClosedRange<Double> { try XCTUnwrap(r.double())...XCTUnwrap(r.double()) }
        func numbers() throws -> [Double] { try XCTUnwrap(r.items { $0.double() }) }
        let moves = try XCTUnwrap(r.byte()), pie = try XCTUnwrap(r.byte()), area = try XCTUnwrap(r.rect())
        let target = try range(), shown = try range(), left = try range(), right = try XCTUnwrap(r.byte()) == 1 ? try range() : nil
        let weights = try numbers(), pops = try numbers(), ticks = try XCTUnwrap(r.items { $0.text() }), other = try XCTUnwrap(r.items { $0.text() })
        let paths = try (0..<XCTUnwrap(r.count())).map { _ in try numbers() }
        return try (moves != 0, pie != 0, area, target, shown, left, right, weights, pops, ticks, other, paths, numbers(), r.rect())
    }

    func testChangingOnlyTheRightAxisReplotsTheSecondSeries() throws {
        func screen(dual: Bool) throws -> Screen {
            let screen = try make("""
            state dual = \(dual)
            state series = [
                ["id": "a", "name": "A", "color": "#34C759", "values": [0.0, 500.0, 1000.0]],
                ["id": "b", "name": "B", "color": "#FF3B30", "values": [0.0, 100.0, 50.0]]
            ]
            on flip() { dual = !dual }
            VStack { Chart(type: .line, series: series, x: [1.0, 2.0, 3.0], dualAxis: dual).height(250).fillWidth() }
            """, held: true)
            screen.frame(size, scale: 2, time: 0)
            return screen
        }
        for dual in [false, true] {
            let current = try screen(dual: dual)
            let before = try plot(current), expected = try plot(screen(dual: !dual))
            XCTAssertEqual(before.left, expected.left)
            XCTAssertNotEqual(before.right, expected.right)
            XCTAssertNotEqual(before.paths.last, expected.paths.last)
            _ = current.runtime.handle("flip", [])
            let changed = try plot(current, after: 1)
            XCTAssertEqual(changed.rightTicks, expected.rightTicks)
            XCTAssertEqual(changed.right, expected.right)
            XCTAssertEqual(changed.paths, expected.paths)
            XCTAssertFalse(try plot(current).isMoving)
        }
    }

    func testTheTooltipStandsOnDevicePixels() throws {
        for (scale, x) in [(1, 60), (1.25, 60.8), (1.5, 91 / 1.5), (2, 60.5)] {
            let screen = try open()
            screen.move(CGPoint(x: 53, y: 120), held: false)
            screen.frame(size, scale: scale, time: 1)
            XCTAssertEqual(try XCTUnwrap(plot(screen).tooltip).minX, x, accuracy: 1e-9)
        }
    }

    func testChangedValuesAreDrawnWithinTheSameScale() throws {
        let screen = try open(), before = try plot(screen).paths
        _ = screen.runtime.handle("raise", [])
        XCTAssertNotEqual(try plot(screen, after: 1).paths, before)
        XCTAssertFalse(try plot(screen).isMoving)
    }

}
