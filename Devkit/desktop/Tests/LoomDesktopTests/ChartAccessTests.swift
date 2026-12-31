@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ChartAccessTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 400, height: 380) }

    private func open(type: String = "line", chart: String = "") throws -> Screen {
        try super.open("""
        state days = [1704067200.0, 1704153600.0, 1704240000.0, 1704326400.0]
        state series = [
            ["id": "y0", "name": "Joined", "color": "#34C759", "values": [10.0, 50.0, 20.0, 30.0]],
            ["id": "y1", "name": "Left", "color": "#FF3B30", "values": [20.0, 40.0, 10.0, 30.0]]
        ]
        state range = [0.2, 0.8]
        state visible = []
        VStack(spacing: 0) {
            Chart(type: .\(type), series: series, x: days, range: $range, visible: $visible\(chart)).fillWidth().frame(height: 250)
            ChartPreview(type: .\(type), series: series, x: days, range: $range, visible: $visible).fillWidth().frame(height: 48)
            ChartLegend(series: series, visible: $visible).fillWidth()
        }
        """)
    }

    func testAChartItsPreviewAndItsLegendAreRead() throws {
        let nodes = try open(chart: ", title: \"Members\"").accessNodes()
        XCTAssertEqual(nodes.map(\.label), ["Members", "Chart range", "Chart series"])
        XCTAssertEqual(nodes.map(\.role), [.image, .slider, .group])
        XCTAssertEqual(nodes.map(\.value), ["line, 2 series", "20%–80%", "Joined, Left"])
        XCTAssertEqual(nodes.map(\.names), [[], ["Shorter Period", "Longer Period", "Reset Range"], ["Joined", "Left"]])
        XCTAssertTrue(nodes.allSatisfy { !$0.allowed.contains(.press) })
    }

    func testAnActionFromBeforeAZoomIsIgnored() throws {
        let screen = try open(type: "percent", chart: ", zoomToPie: true")
        let old = try node(screen, "Chart range")
        screen.click(CGPoint(x: 200, y: 100))
        screen.frame(size, scale: 1, time: 0)
        let value = try node(screen, "Chart range").value
        screen.perform(old, .named, value: 0, text: "")
        XCTAssertEqual(try node(screen, "Chart range").value, value)
    }
}
