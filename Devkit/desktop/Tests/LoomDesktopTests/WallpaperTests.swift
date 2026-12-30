@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class WallpaperTests: XCTestCase {
    private let four = "[\"#7FA381\", \"#FFF5C5\", \"#336F55\", \"#FBE37D\"]"

    private func shot(_ body: String) throws -> Data {
        return try pictureData("ZStack { \(body) }.fillWidth().fillHeight()", CGSize(width: 100, height: 100))
    }

    private func wallpaperStage() throws -> PaintStage {
        try PaintStage("""
        state phase = 0
        state shown = true
        ZStack { if shown { Rect().gradient(colors: \(four), type: "wallpaper", phase: phase).frame(width: 60, height: 60) } }
        """, CGSize(width: 200, height: 200), paper: .clear)
    }

    func testUntrustedWallpaperClampsTransitionDuration() throws {
        for (trust, duration) in [(LoomTrust.app, 60.0), (.untrusted, 10.0)] {
            let stage = try PaintStage("""
            state phase = 0
            Rect().gradient(colors: \(four), type: "wallpaper", phase: phase, duration: 60).frame(width: 60, height: 60)
            """, trust: trust)
            stage.frame(0)
            XCTAssertNotNil(stage.frame(1, ["phase": .int(1)]))
            XCTAssertNotNil(stage.frame(duration + 0.9))
            XCTAssertNil(stage.frame(duration + 1))
        }
    }

    func testReduceMotionStopsTheSwirlAndDoesNotReplayIt() throws {
        let stage = try wallpaperStage()
        stage.frame(0)
        stage.set("phase", .int(1))
        XCTAssertNotNil(stage.frame(1))
        hold(LoomStandardLibrary.reduceMotionOverride, true) { LoomStandardLibrary.reduceMotionOverride = $0 }
        XCTAssertNil(stage.frame(1.1))
        stage.set("phase", .int(2))
        XCTAssertNil(stage.frame(1.2))
        LoomStandardLibrary.reduceMotionOverride = false
        XCTAssertNil(stage.frame(1.3))
        stage.set("phase", .int(3))
        XCTAssertNotNil(stage.frame(1.4))
    }

    func testOnlyAMorphAsksForFramesAndAHiddenWallpaperIsForgotten() throws {
        let stage = try wallpaperStage()
        XCTAssertNil(stage.frame(0))
        func counts() throws -> [Int] {
            var reply = try XCTUnwrap(stage.screen.hostedPage?.observe([.string("wallpaperCounts")]))
            return try [XCTUnwrap(reply.count()), XCTUnwrap(reply.count())]
        }
        XCTAssertEqual(try counts(), [1, 1])
        stage.set("phase", .int(1))
        XCTAssertNotNil(stage.frame(1))
        XCTAssertNotNil(stage.frame(1.4))
        XCTAssertNil(stage.frame(1.5))
        stage.set("shown", .bool(false))
        XCTAssertNil(stage.frame(2))
        XCTAssertEqual(try counts(), [0, 1])
        stage.size.width += 1
        XCTAssertNil(stage.frame(3))
        XCTAssertEqual(try counts(), [0, 0])
    }

    func testASmallerCanvasPaintsOnlyItsOwnPixels() throws {
        func render(_ colors: String, width: Int, height: Int, canvas: String) throws -> Data {
            try PaintStage("""
            ZStack(alignment: .topLeading) {
                Rect().fill("#202830").frame(width: 160, height: 110)
                Rect().gradient(colors: \(colors), type: "wallpaper"\(canvas)).frame(width: \(width), height: \(height))
            }.frame(width: 160, height: 110)
            """, CGSize(width: 160, height: 110)).shot()
        }

        for colors in [##"["#ff0000"]"##, ##"["#ff0000", "#0000ff"]"##, four] {
            let reference = try render(colors, width: 64, height: 48, canvas: "")
            let explicitCanvas = try render(colors, width: 160, height: 110, canvas: ", canvas: [64, 48]")
            XCTAssertEqual(explicitCanvas, reference, colors)
        }
    }

    func testTheSwirlFollowsThePhaseTheCanvasAndTheCorners() throws {
        func swirl(_ options: String = "", _ modifiers: String = "") throws -> Data {
            try shot("Rect().gradient(colors: \(four), type: \"wallpaper\"\(options)).frame(width: 80, height: 60)\(modifiers)")
        }
        let plain = try swirl()
        XCTAssertNotEqual(plain, try shot("Rect().gradient(colors: \(four)).frame(width: 80, height: 60)"))
        XCTAssertEqual(plain, try swirl(", phase: 8"))
        XCTAssertEqual(plain, try swirl(", canvas: [80, 60]"))
        for other in [try swirl(", phase: 1"), try swirl(", canvas: \"screen\""), try swirl("", ".cornerRadius(20)"), try swirl("", ".opacity(0.5)")] { XCTAssertNotEqual(plain, other) }
        XCTAssertEqual(try swirl(", canvas: \"screen\""), try swirl(", canvas: [100, 100]"))
    }

    private func patterned(_ options: String, _ modifiers: String = "", colors: String = "[\"#6080a0\", \"#6080a0\"]", prepare: (Screen) throws -> Void = { _ in }) throws -> Data {
        let folder = try temporaryFolder()
        let sample = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../media/fixtures/sample.jpg").standardizedFileURL
        try FileManager.default.copyItem(at: sample, to: folder.appendingPathComponent("stars.jpg"))
        try Data(#"{"stars": "stars.jpg"}"#.utf8).write(to: folder.appendingPathComponent("media.json"))
        let source = "ZStack { Rect().gradient(colors: \(colors), type: \"wallpaper\"\(options)).frame(width: 120, height: 100)\(modifiers) }.fillWidth().fillHeight()"
        try Data(source.utf8).write(to: folder.appendingPathComponent("wall.loom"))
        let picture = folder.appendingPathComponent("out.png")
        let options = try Options([folder.appendingPathComponent("wall.loom").path, "--media", folder.appendingPathComponent("media.json").path, "--size", "160x120", "--shot", picture.path])
        let screen = try Screen(options)
        try prepare(screen)
        XCTAssertTrue(try Desktop.run(screen, options))
        return try Data(contentsOf: picture)
    }

    func testThePatternFollowsItsOptions() throws {
        let plain = try patterned(""), mixed = try patterned(", pattern: \"stars\"")
        XCTAssertNotEqual(plain, mixed)
        XCTAssertEqual(plain, try patterned(", pattern: \"stars\", intensity: 0"))
        XCTAssertEqual(plain, try patterned(", pattern: \"missing\""))
        for options in [", intensity: 100", ", invert: true", ", patternSize: [300, 100]", ", canvas: [300, 300]"] {
            XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"" + options), options)
        }
        XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"", ".cornerRadius(30)"))
        XCTAssertNotEqual(mixed, try patterned(", pattern: \"stars\"", ".opacity(0.5)"))
        let turn = ".rotation3D(30, axis: \"y\")"
        let flat = try patterned(", pattern: \"missing\"", turn)
        XCTAssertNotEqual(flat, try patterned(", pattern: \"stars\"", turn))
        XCTAssertNotEqual(flat, try patterned("", turn))
        XCTAssertNotEqual(try patterned(", pattern: \"stars\"", colors: "[]"), try patterned("", ".hidden(true)"))
    }
    func testAPatternOfTheHostIsPaintedLikeAPatternOfTheDocument() throws {
        for options in ["", ", invert: true", ", patternSize: [300, 100]"] {
            var asked: [CGSize] = []
            let hosted = try patterned(", pattern: \"app:stars\"" + options) { screen in
                let images = screen.images
                guard case let .bitmap(id, scale)? = images.art("stars") else { return XCTFail("The picture isn't a bitmap") }
                images.asksHost = { $0 == "app:stars" }
                images.host = { name, size in
                    asked.append(size)
                    return name == "app:stars" ? HostPicture(id: id, scale: scale) : nil
                }
            }
            XCTAssertFalse(asked.isEmpty)
            XCTAssertEqual(hosted, try patterned(", pattern: \"stars\"" + options), options)
        }
        let pending = try patterned(", pattern: \"app:stars\"") { $0.images.asksHost = { $0 == "app:stars" } }
        XCTAssertEqual(pending, try patterned(""))
    }
}
