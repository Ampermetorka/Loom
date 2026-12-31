@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
import LoomCore
import LoomUI
import XCTest

final class TurnedTests: XCTestCase {
    private func shot(_ body: String, _ steps: [String] = []) throws -> Data {
        return try pictureData("ZStack { \(body) }.fillWidth().fillHeight()", CGSize(width: 160, height: 120), steps)
    }

    func testAStretchedViewKeepsTheBlendsAndBackdropsInIt() throws {
        guard loom_glass_supported() else { return }
        let sheet = "Rect().fill(\"yellow\").cornerRadius(12).frame(width: 60, height: 60)", dot = "Circle().fill(\"blue\").frame(width: 30, height: 30)"
        let multiply = ".blend(\"multiply\")", scale = ".scale(x: 2, y: 1)"
        XCTAssertEqual(try shot("ZStack { \(sheet) \(dot)\(multiply) }\(scale)"), try shot("ZStack { \(sheet)\(scale) \(dot)\(multiply)\(scale) }"))
        let mixed = try shot("ZStack { \(sheet)\(scale) ZStack { \(dot)\(scale) }\(multiply) }")
        XCTAssertNotEqual(mixed, try shot("ZStack { \(sheet)\(scale) ZStack { \(dot)\(scale) } }"))
        XCTAssertEqual(try shot("ZStack { \(sheet)\(scale) ZStack { \(dot) }\(multiply)\(scale) }"), mixed)
        XCTAssertEqual(try shot("ZStack { \(sheet) ZStack { \(dot) }\(multiply) }\(scale)"), mixed)
        func panel(_ modifier: String) -> String {
            "ZStack { Rect().fill(\"red\").frame(width: 140, height: 80) Rect().fill(\"blue\").frame(width: 40, height: 80) ZStack { Rect().backdrop(\"popover\").cornerRadius(10).frame(width: 50, height: 40) }\(modifier) }"
        }
        let live = try shot(panel(scale)), flat = try shot(panel(".scale(x: -2, y: 1)"))
        XCTAssertEqual(try shot(panel(".transform(matrix: [2, 0, 0, 1, 0, 0])")), live)
        XCTAssertGreaterThan(try zip(pixels(of: live, count: 320 * 240), pixels(of: flat, count: 320 * 240)).map { abs(Int($0) - Int($1)) }.max() ?? 0, 100)
    }

    private func color(_ body: String, _ x: Double, _ y: Double) throws -> [Int] {
        let picture = try XCTUnwrap(TestPNG.decode(shot(body))), scale = Double(picture.width) / 160
        let color = picture.rgb(Int(x * scale), Int(y * scale))
        return [color.r, color.g, color.b]
    }

    func testAGlassPanelInAViewWithDepthShowsTheWindow() throws {
        func panel(_ window: String) throws -> [Int] {
            try color("ZStack { Rect().fill(\"\(window)\").frame(width: 160, height: 120) ZStack { ZStack { }.frame(width: 80, height: 60).glass() }.transform(matrix: [1, 0, 0, 0.004, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]) }", 80, 60)
        }
        let red = try panel("#ff0000"), blue = try panel("#0000ff")
        XCTAssertGreaterThan(red[0] - blue[0], 60)
        XCTAssertGreaterThan(blue[2] - red[2], 60)
    }

    func testAChildNearTheEyeLeavesItsParentATrapezoid() throws {
        let child = "Rect().fill(\"#0000ff\").frame(width: 80, height: 10).rotation3D(80, axis: \"y\", perspective: 30)"
        let parent = "ZStack { Rect().fill(\"#ff0000\").frame(width: 80, height: 60) \(child) }.frame(width: 80, height: 60).rotation3D(45, axis: \"y\", perspective: 120)"
        XCTAssertEqual(try color(parent, 100, 60), [255, 0, 0])
        XCTAssertGreaterThan(try color(parent, 106, 60)[1], 200)
    }

    private func capture(_ drawing: @escaping () -> Void) throws -> Data {
        try paintedData(CGSize(width: 100, height: 100)) { _ in
            Canvas().fill(CGRect(x: 0, y: 0, width: 100, height: 100), Ink(1, 1, 1))
            drawing()
        }
    }

    private func pixels(_ drawing: @escaping () -> Void) throws -> [UInt8] { try pixels(of: capture(drawing), count: 100 * 100) }

    private func pixels(of picture: Data, count: Int) throws -> [UInt8] {
        try capturedPixels(picture, byteCount: count * 4) { _ = try capture($0) }
    }

    func testAPartAboveHostViewsStaysInItsTurnedView() throws {
        DesktopStage.install()
        defer { Desktop.leaveStage() }
        let size = CGSize(width: 100, height: 100)
        for turn in ["", ".rotation3D(40, axis: \"y\")", ".rotation3D(40, axis: \"x\")"] {
            let view = "ZStack(alignment: .bottomTrailing) { Rect().fill(\"#0000ff\") Rect().fill(\"#00ff00\").frame(width: 24, height: 20).aboveNatives() }.frame(width: 80, height: 60)\(turn)"
            let document = try LoomCompiler.compile("ZStack { \(view) }.fillWidth().fillHeight()", trust: .app)
            let window = LoomPlatformWindow(size: size)
            let page = LoomView(document: document, context: LoomUIContext(theme: .light, localize: { $0 }), frame: window.root.bounds, trust: .app)
            window.root.addSubview(page)
            page.addSubview(LoomHostView(frame: page.bounds))
            let stage = try DesktopStage(window, title: "Turned")
            stage.show()
            defer { page.removeFromSuperview() }
            let shown = try pixels(of: pictureData(stage.screen, ["--scale", "1"]), count: 100 * 100)
            XCTAssertTrue(try XCTUnwrap(page.surface as? Screen).painter.scrollPlanes.contains(.view), turn)
            let green = (0..<100 * 100).filter { shown[$0 * 4 + 1] > 200 && shown[$0 * 4] < 100 && shown[$0 * 4 + 2] < 100 }
            XCTAssertGreaterThan(green.count, 200, turn)
            XCTAssertTrue(green.allSatisfy { $0 % 100 > 50 && $0 / 100 > 50 }, turn)
        }
    }

    func testAFoldedViewThatBlendsIsNotDrawnTwiceAgain() throws {
        let shader = "shader plain \"\"\"\nLOOM_FILL(plain) { return half4(0, 0, 1, 1); }\n\"\"\"\n"
        func painter(_ blend: String, shown: Double) throws -> (paint: () throws -> [UInt8], show: (Double) -> Void) {
            let view = "ZStack { MetalView(\"plain\").fillWidth().fillHeight() ZStack { Rect().fill(\"#00ff00\")\(blend) }.frame(width: 24, height: 20).opacity(shown) }.frame(width: 80, height: 60).rotation3D(40, axis: \"y\").rotation(20)"
            let stage = try PaintStage(shader + "state shown = \(shown)\nZStack { \(view) }.fillWidth().fillHeight()", CGSize(width: 100, height: 100), paper: .clear, trust: .app)
            return ({ try self.pixels { stage.frame(0) } }, { stage.set("shown", .double($0)) })
        }
        let folded = try painter(".blend(\"plusL\")", shown: 1), plain = try painter("", shown: 0)
        _ = try folded.paint()
        let flat = try folded.paint()
        for _ in 0..<70 { XCTAssertEqual(try folded.paint(), flat) }
        folded.show(0)
        _ = try folded.paint()
        let deep = try plain.paint()
        XCTAssertEqual(try folded.paint(), deep)
        folded.show(1)
        _ = try folded.paint()
        XCTAssertEqual(try folded.paint(), flat)
        XCTAssertNotEqual(flat, deep)
    }
}
