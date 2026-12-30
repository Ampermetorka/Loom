@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ChartOutlineTests: XCTestCase {
    private static let size = CGSize(width: 320, height: 240)

    private static func source(_ type: String) -> String {
        """
        state kind = "\(type)"
        state shift = 0
        state room = 320
        state tint = "#3497ED"
        state shown = [0.2, 0.8]
        state visible = ["a", "b"]
        state moves = false
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                let days = map(range(90), i => 1704067200 + i * 86400)
                let up = map(days, (d, i) => 100 + i * 3 + i * 37 % 41)
                let down = map(days, (d, i) => 400 - i + i * 53 % 29)
                let series = [["id": "a", "name": "A", "color": tint, "darkColor": tint, "values": up], ["id": "b", "name": "B", "color": "#FF9500", "darkColor": "#FF9500", "values": down]]
                VStack(spacing: 0, alignment: .leading) {
                    Chart(type: kind, series: series, x: days, range: shown, visible: visible, dualAxis: kind == "line", animated: moves).frame(width: 300, height: 180).id("chart")
                    ChartPreview(type: kind, series: series, x: days, range: shown, visible: visible, animated: moves).frame(width: 300, height: 48).id("preview")
                }.offset(x: shift, y: 0)
            }.frame(width: room, height: 240).clip()
        }.frame(width: 320, height: 240, alignment: .topLeading)
        """
    }

    private func screen(_ type: String, _ state: [String: Value] = [:], theme: String = "Day") throws -> Screen {
        try Screen(document: LoomCompiler.compile(Self.source(type)), title: "", size: Self.size, state: state, palette: Palette(file: nil, name: theme))
    }

    private func settled(_ screen: Screen, scale: Int = 1) throws -> Data {
        try pictureData(screen, ["--scale", "\(scale)"], steps: [.wait(5)])
    }

    func testAChartFollowsItsPlaceRangeColorAndSeries() throws {
        let changes: [(String, Value)] = [("shift", .double(7.5)), ("tint", .string("#AF52DE")), ("room", .int(170)), ("shown", .list([.double(0.4), .double(1)])),
                                          ("visible", .list([.string("b")])), ("kind", .string("step"))]
        for type in ["line", "area", "stackedBars"] {
            var earlier = try settled(screen(type))
            for count in changes.indices {
                let changed = try screen(type)
                let before = changes[..<count]
                let (name, value) = changes[count]
                before.forEach { changed.runtime.set($0.0, $0.1) }
                changed.frame(Self.size, scale: 1, time: 0)
                changed.frame(Self.size, scale: 1, time: 0.1)
                changed.runtime.set(name, value)
                let shot = try settled(changed)
                XCTAssertEqual(shot, try settled(screen(type, Dictionary(uniqueKeysWithValues: before + [(name, value)]))), "\(type) \(name)")
                XCTAssertNotEqual(shot, earlier, "\(type) \(name)")
                earlier = shot
            }
        }
    }

    func testAChartFollowsThePointerScaleAndTheme() throws {
        let night = try Palette(file: nil, name: "Night")
        for type in ["line", "bars", "stackedBars"] {
            let changes: [(String, Int, (Screen) -> Void)] = [
                ("pointer", 1, { $0.move(CGPoint(x: 160, y: 130), held: false) }),
                ("scale", 2, { _ in }),
                ("theme", 1, { $0.theme = night }),
            ]
            let plain = try settled(screen(type))
            for (name, scale, change) in changes {
                let changed = try screen(type)
                let fresh = try screen(type)
                changed.frame(Self.size, scale: 1, time: 0)
                changed.frame(Self.size, scale: 1, time: 0.1)
                change(changed)
                fresh.frame(Self.size, scale: Double(scale), time: 0)
                change(fresh)
                let shot = try settled(changed, scale: scale)
                XCTAssertEqual(shot, try settled(fresh, scale: scale), "\(type) \(name)")
                if name != "scale" { XCTAssertNotEqual(shot, plain, "\(type) \(name)") }
            }
        }
    }
}
