#if os(Linux) || os(Windows)
import LoomCore
@testable import LoomRenderer
import XCTest

final class RustHostedCursorTests: ScreenTestCase {
    func testAChartKeepsItsPointerFromSwift() throws {
        let wasOn = RustHostedPage.isOn
        defer { RustHostedPage.isOn = wasOn }
        RustHostedPage.isOn = true
        let screen = try open(##"""
        state changed = false
        VStack(alignment: .leading, spacing: 0) {
            ChartPreview(type: .line, series: [["id": "y", "name": "Joined", "color": "#34C759", "values": [10.0, 50.0, 20.0, 30.0]]], x: [1704067200.0, 1704153600.0, 1704240000.0, 1704326400.0], range: [0.2, 0.8], visible: ["y"]).frame(width: 200, height: 48).busy(changed)
            Rect().frame(width: 100, height: 40).cursor("pointingHand").onTap {}
        }
        """##)
        func shown() -> String {
            time += 1
            screen.frame(size, scale: 1, time: time)
            XCTAssertTrue(screen.drawsRustPage)
            return (screen.shownCursor ?? nil).map(String.init) ?? "-"
        }
        var line = ""
        for y in stride(from: 5.0, to: 200, by: 10) {
            for x in [10.0, 60, 150] {
                screen.move(CGPoint(x: x, y: y), held: false)
                line += shown()
            }
        }
        XCTAssertEqual(line, "------------------" + "-33-33-33-33" + "11-11-11-11-" + "------------------")
        for y in [10.0, 30] {
            screen.show(["changed": .bool(false)])
            screen.move(CGPoint(x: 20, y: y), held: false)
            XCTAssertEqual(shown(), "-")
            screen.show(["changed": .bool(true)])
            XCTAssertEqual(shown(), "-")
        }
        for (start, cursor) in [(CGPoint(x: 20, y: 30), "-"), (CGPoint(x: 20, y: 120), "1")] {
            screen.move(start, held: false)
            screen.down(start, button: 0, clicks: 1, modifiers: 0)
            screen.move(CGPoint(x: 150, y: 150), held: true)
            XCTAssertEqual(shown(), cursor)
            screen.up(CGPoint(x: 150, y: 150), button: 0, clicks: 1, modifiers: 0)
            XCTAssertEqual(shown(), "-")
        }
    }
}
#endif
