@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class GameTests: SteppedScreenTestCase {
    override var size: CGSize { CGSize(width: 160, height: 120) }
    override var holdsClock: Bool { true }

    private func open(_ source: String) throws -> Screen {
        GlassHost.capturing = false
        return try super.open(source)
    }

    private func rect(_ color: String, _ x: Double, _ y: Double, _ width: Double, _ height: Double) -> String {
        "Rect().fill(\"\(color)\").frame(width: \(width), height: \(height)).offset(x: \(x), y: \(y))\n"
    }

    func testAPictureFromAFileIsShownOnceItIsRead() throws {
        let folder = try temporaryFolder()
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGNgYGD4//8/AAYBAv4CsjmuAAAAAElFTkSuQmCC")).write(to: folder.appendingPathComponent("two.png"))
        try Data(#"{"two": "two.png"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        func shot(_ body: String) throws -> Data {
            let page = "import p2d\nspritesheet two(image: \"two\", frame: [2, 1], clips: [\"idle\": [\"frames\": [0]]], columns: 1)\nZStack(align: .topLeading) { \(body) }.frame(width: 160, height: 120)"
            try Data(page.utf8).write(to: folder.appendingPathComponent("page.loom"))
            let picture = folder.appendingPathComponent("out.png")
            let options = try Options([folder.appendingPathComponent("page.loom").path, "--media", folder.appendingPathComponent("media.json").path,
                                       "--size", "160x120", "--scale", "1", "--wait", "0.2", "--shot", picture.path])
            XCTAssertTrue(try Desktop.run(Screen(options), options))
            return try Data(contentsOf: picture)
        }
        XCTAssertEqual(try shot("Sprite(\"two\", scale: 32).offset(x: 8, y: 8)"), try shot(rect("#000000", 8, 8, 32, 32) + rect("#ffffff", 40, 8, 32, 32)))
    }

    func testTheCameraMovesPressesWithTheViews() throws {
        let screen = try open("""
        import p2d
        state taps = 0
        state fixed = 0
        ZStack(align: .topLeading) {
            Physics(gravity: [0, 0], bounds: false, camera: .fixed(at: [500, 300], zoom: 2)) {
                Rect().frame(width: 20, height: 20).offset(x: 500, y: 300).onTap { taps += 1 }.id("card")
                Rect().frame(width: 20, height: 20).offset(x: 460, y: 290).body(.dynamic, drag: true).id("ball")
            }.frame(width: 160, height: 120).id("world")
            Text("score").frame(width: 60, height: 20).onTap { fixed += 1 }
        }.frame(width: 160, height: 120)
        """)
        let card = try element(screen, "card"), ball = try element(screen, "ball")
        XCTAssertEqual(screen.window(card).apply(CGPoint(x: 0, y: 0)), CGPoint(x: 80, y: 60))
        XCTAssertEqual(screen.window(card).apply(CGPoint(x: 20, y: 20)), CGPoint(x: 120, y: 100))
        XCTAssertEqual(Painter.window(card, screen.painter.bodies).apply(CGPoint(x: 20, y: 20)), CGPoint(x: 120, y: 100))
        screen.click(CGPoint(x: 118, y: 98))
        XCTAssertEqual(screen.runtime.value(of: "taps"), .int(1))
        screen.click(CGPoint(x: 125, y: 98))
        screen.click(CGPoint(x: 78, y: 98))
        XCTAssertEqual(screen.runtime.value(of: "taps"), .int(1))
        screen.click(CGPoint(x: 10, y: 10))
        XCTAssertEqual(screen.runtime.value(of: "fixed"), .int(1))
        let start = screen.window(ball).apply(CGPoint(x: 10, y: 10))
        XCTAssertEqual(start.x, 20, accuracy: 0.001)
        XCTAssertEqual(start.y, 60, accuracy: 0.001)
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 60, y: 60), held: true)
        run(screen, 1)
        let end = screen.window(ball).apply(CGPoint(x: 10, y: 10))
        XCTAssertEqual(end.x, 60, accuracy: 6)
        screen.up(CGPoint(x: 60, y: 60), button: 0, clicks: 1, modifiers: 0)
    }
}
