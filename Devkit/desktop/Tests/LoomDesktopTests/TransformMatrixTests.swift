@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TransformMatrixTests: XCTestCase {
    private let size = CGSize(width: 240, height: 200)
    private var captured = false

    private func open(_ body: String) throws -> Screen {
        let source = "state m = nil\nZStack { \(body) }.frame(width: 240, height: 200)"
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.clock.uptime = { 0 }
        return screen
    }

    private func draw(_ screen: Screen, at time: Double = 0) -> Affine? {
        screen.frame(size, scale: 1, time: time)
        guard let art = screen.hostedPage?.presentedArt() else { XCTFail("Missing Rust drawing"); return nil }
        captured = art.last?.projected == true
        return art.last?.place
    }

    private func face(_ modifiers: String) throws -> Screen {
        try open("ZStack { Media(\"ink\").frame(width: 40, height: 20) }.frame(width: 40, height: 20)\(modifiers).onTap { emit(\"tap\") }.accessibilityLabel(\"Face\")")
    }

    private func point(_ p: CGPoint, _ x: Double, _ y: Double, line: UInt = #line) {
        XCTAssertEqual(Double(p.x), x, accuracy: 1e-7, line: line)
        XCTAssertEqual(Double(p.y), y, accuracy: 1e-7, line: line)
    }

    private func pointed(_ modifiers: String) throws -> (screen: Screen, pose: Affine) {
        let screen = try face(modifiers)
        _ = draw(screen)
        screen.move(CGPoint(x: 130, y: 105), held: false)
        for i in 1...120 { _ = draw(screen, at: Double(i) / 60) }
        return (screen, try XCTUnwrap(draw(screen, at: 3)))
    }

    func testThePointerMovesThePictureBeforeTheMatrixAndLeavesTheClicks() throws {
        let (screen, pose) = try pointed(".pointerTransform(parallaxX: 40, raw: true).transform(matrix: [2, 0, 0, 1, 0, 0])")
        point(pose.apply(.zero), 120, 90)
        XCTAssertTrue(captured)
        point(try XCTUnwrap(screen.hit(CGPoint(x: 100, y: 100), Screen.interactive)).local, 10, 10)
        XCTAssertNil(screen.hit(CGPoint(x: 180, y: 100), Screen.interactive))
    }

    func testDayAndNightPicturesOfSlantedContentsAndClips() throws {
        let folder = try temporaryFolder()
        try XCTUnwrap(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGNgYGD4//8/AAYBAv4CsjmuAAAAAElFTkSuQmCC")).write(to: folder.appendingPathComponent("two.png"))
        let media = folder.appendingPathComponent("media.json")
        try Data(#"{"two": "two.png"}"#.utf8).write(to: media)
        let file = folder.appendingPathComponent("page.loom"), output = folder.appendingPathComponent("shot.png")
        for theme in ["Day", "Night"] {
            func shot(_ body: String, _ modifier: String = "") throws -> Data {
                try Data("ZStack { \(body)\(modifier) }.fillWidth().fillHeight().background(.background)".utf8).write(to: file)
                let options = try Options([file.path, "--media", media.path, "--theme", theme, "--size", "160x120", "--scale", "1", "--wait", "0.1", "--shot", output.path])
                let screen = try Screen(options)
                screen.clock.uptime = { 0 }
                XCTAssertTrue(try Desktop.run(screen, options))
                return try Data(contentsOf: output)
            }
            let slant = ".transform(matrix: [1, 0, 0.5, 1, 0, 0])"
            let views = [
                "Text(\"Loom\").font(24).foreground(.text)",
                "Image(\"two\").contentMode(\"stretch\").frame(width: 60, height: 40)",
                "Rect().frame(width: 60, height: 40).gradient(colors: [.accent, .red]).border(.text, width: 3)",
                "Rect().fill(.accent).frame(width: 60, height: 40).shadow(radius: 6, y: 8)",
                "Path(\"M0 0 L60 20 L0 40 Z\").frame(width: 60, height: 40).fill(.accent)"
            ]
            for view in views {
                let base = try shot(view), tilted = try shot(view, slant)
                XCTAssertNotEqual(tilted, base, view)
                XCTAssertNotEqual(tilted, try shot(view, ".transform(matrix: [1, 0, -0.5, 1, 0, 0])"), view)
                XCTAssertEqual(base, try shot(view, ".transform(matrix: [1, 0, 0, 1, 0, 0])"), view)
                XCTAssertEqual(tilted, try shot(view, ".transform(matrix: [1, 0, 0, 0, 0.5, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])"), view)
            }
            XCTAssertEqual(try shot(views[0], ".keyframes(matrix: [[2, 0, 0, 1, 0, 0], [2, 0, 0, 1, 0, 0]], duration: 1).scrub(by: 0.5)"),
                           try shot(views[0], ".transform(matrix: [2, 0, 0, 1, 0, 0])"))
            let blended = "Rect().fill(.accent).frame(width: 30, height: 40).cornerRadius(10).blend(\"multiply\")"
            func over(_ modifier: String) throws -> Data { try shot("Rect().fill(.red).frame(width: 60, height: 60)\n\(blended)\(modifier)") }
            XCTAssertEqual(try over(".transform(matrix: [2, 0, 0, 1, 0, 0])"), try over(".scale(x: 2, y: 1)"))
            let box = "Rect().fill(.accent).frame(width: 40, height: 40)"
            let hidden = "ZStack { \(box).transform(matrix: [1, 0, 0, 1, 50, 0]) }.frame(width: 40, height: 40)"
            XCTAssertEqual(try shot(hidden, ".clip()"), try shot("ZStack {}"))
            XCTAssertNotEqual(try shot(hidden), try shot("ZStack {}"))
        }
    }
}
