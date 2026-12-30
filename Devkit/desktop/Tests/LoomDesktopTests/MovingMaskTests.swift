@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class MovingMaskTests: XCTestCase {
    private func stage(_ source: String) throws -> PaintStage { try PaintStage(source, CGSize(width: 200, height: 100), paper: Ink(1, 1, 1)) }

    private func shot(_ source: String, at time: Double) throws -> Data {
        let stage = try stage(source)
        return try paintedData(stage.size) { _ in stage.frame(time) }
    }

    func testOnlyAMovingMaskOnScreenAsksForFrames() throws {
        func next(_ modifiers: String) throws -> Double? { try stage("ZStack { Text(\"Thinking\")\(modifiers) }.frame(width: 200, height: 100)").frame(0.4) }
        for mask in ["shimmer", "pending", "thinking"] { XCTAssertNotNil(try next(".mask(\"\(mask)\")"), mask) }
        XCTAssertNil(try next(""))
        XCTAssertNil(try next(".mask(\"circle\")"))
        XCTAssertNotNil(try next(".mask(\"shimmer\").rotation(20)"))
        XCTAssertNil(try next(".mask(\"shimmer\").offset(x: 400)"))
    }

    func testAMaskFadesTheViewAndItsChildren() throws {
        func text(_ modifiers: String) -> String { "ZStack { Text(\"Thinking\").font(24)\(modifiers) }.frame(width: 200, height: 100)" }
        let plain = try shot(text(""), at: 0.8)
        for mask in ["shimmer", "pending", "thinking"] {
            XCTAssertNotEqual(plain, try shot(text(".mask(\"\(mask)\")"), at: 0.8), mask)
            XCTAssertNotEqual(try shot(text(".mask(\"\(mask)\")"), at: 0.3), try shot(text(".mask(\"\(mask)\")"), at: 0.6), mask)
        }
        XCTAssertEqual(plain, try shot(text(".mask([\"value\": \"pending\", \"alpha\": 1])"), at: 0.8))
        let row = "HStack { Rect().fill(\"red\").frame(width: 40, height: 40) Text(\"abc\") }"
        XCTAssertNotEqual(try shot(row, at: 0.8), try shot(row + ".mask(\"shimmer\")", at: 0.8))
        XCTAssertEqual(try shot(row + ".mask(\"shimmer\")", at: 0), try shot(row + ".opacity(0.35)", at: 0))
    }

    func testKeyframesMoveAPathMask() throws {
        func drawn(_ mask: String, _ frames: String = "", shape: String = "Rect()") throws -> Data {
            let frames = frames.isEmpty ? "" : ".keyframes(\(frames), duration: 1, curve: \"linear\").scrub(by: 0.5)"
            return try shot("ZStack { \(shape).fill(\"red\").frame(width: 80, height: 80)\(mask)\(frames) }.frame(width: 200, height: 100)", at: 0)
        }
        func line(_ data: String, _ width: Int) -> String { ".mask(path: \"\(data)\", stroke: \(width))" }
        XCTAssertEqual(try drawn(line("M10 40 H70", 12), "strokeEnd: [0, 1]"), try drawn(line("M10 40 H40", 12)))
        XCTAssertEqual(try drawn(line("M10 40 H70", 12), "strokeStart: [0, 1]"), try drawn(line("M40 40 H70", 12)))
        XCTAssertEqual(try drawn(line("M10 40 H70", 12), "lineWidth: [2, 38]"), try drawn(line("M10 40 H70", 20)))
        XCTAssertEqual(try drawn(line("M10 40 H70", 12), "lineWidth: [0, 0]"), try drawn(".hidden(true)"))
        let outline = ".mask(path: \"M10 40 H70\", outline: [12])"
        XCTAssertEqual(try drawn(outline, "strokeEnd: [0, 1], lineWidth: [2, 38]"), try drawn(outline))
        let narrow = "M0 0 H20 V80 H0 Z", wide = "M0 0 H60 V80 H0 Z", wipe = "path: [\"\(narrow)\", \"M0 0 H100 V80 H0 Z\"]"
        for shape in ["Rect()", "Path(\"M0 0 H80 V80 H0 Z\")"] {
            XCTAssertEqual(try drawn(".mask(path: \"\(narrow)\")", wipe, shape: shape), try drawn(".mask(path: \"\(wide)\")", shape: shape))
        }
    }

    func testStrokeTracksMoveAPathMaskAndTheStrokesBehindIt() throws {
        func drawn(_ content: String...) throws -> Data {
            try shot("ZStack { ZStack(alignment: .topLeading) {\n\(content.joined(separator: "\n"))\n}.frame(width: 80, height: 80) }.frame(width: 200, height: 100)", at: 0)
        }
        func rect(_ color: String, _ x: Int, _ y: Int, _ width: Int, _ height: Int) -> String { "Rect().fill(\"\(color)\").frame(width: \(width), height: \(height)).offset(x: \(x), y: \(y))" }
        func moving(_ view: String, _ mask: String, _ tracks: String) -> String {
            "\(view).frame(width: 80, height: 80).mask(path: \"\(mask)\", stroke: 80).keyframes(\(tracks), duration: 1, curve: \"linear\").scrub(by: 0.5)"
        }
        let border = "Rect().fill(\"#00ff00\").border(\"#ff0000\", 10, dash: [20, 10])"
        XCTAssertEqual(try drawn(moving(border, "M0 40 H80", "strokeEnd: [0, 1]")),
                       try drawn(rect("#00ff00", 0, 0, 40, 80), rect("#ff0000", 5, 0, 20, 10), rect("#ff0000", 35, 0, 5, 10)))
        let drawing = "Svg(\"\"\"<svg viewBox='0 0 80 80'><path d='M0 40 H80' stroke='#ff0000' stroke-width='30' fill='none'/></svg>\"\"\")"
        XCTAssertEqual(try drawn(moving(drawing, "M40 0 V80", "strokeEnd: [0, 1], lineWidth: [20, 60]")), try drawn(rect("#ff0000", 20, 20, 20, 20)))
    }

    func testARevealClipsTheTextAndItsBackground() throws {
        func drawn(_ frames: String) throws -> Data { try shot("ZStack { Text(\"Hello world\").font(24).padding(10).background(\"#ffff00\")\(frames) }.frame(width: 200, height: 100)", at: 0) }
        func reveal(_ progress: Double) -> String { ".keyframes(reveal: [0, 11], duration: 1).scrub(by: \(progress))" }
        let whole = try drawn(""), empty = try drawn(".hidden(true)"), half = try drawn(reveal(0.5))
        XCTAssertEqual(try drawn(reveal(0)), empty)
        XCTAssertEqual(try drawn(reveal(1)), whole)
        XCTAssertNotEqual(half, whole)
        XCTAssertNotEqual(half, empty)
        XCTAssertNotEqual(half, try drawn(reveal(0.7)))
        let ending = "Text(\"Hello world\").font(24).keyframes(reveal: [0, 5], duration: 1)"
        XCTAssertEqual(try PaintStage(ending).shot(0, 2, 3), try PaintStage(ending + ".scrub(by: 1)").shot())
        XCTAssertNotEqual(try PaintStage(ending).shot(0, 2, 3), try PaintStage("Text(\"Hello world\").font(24)").shot())
    }

    func testARevealOpensChangingLettersAsFarAsTheTextUnderThem() throws {
        func drawn(_ text: String, _ tracks: String) throws -> Data {
            try shot("ZStack { Text(\"\(text)\").font(24).background(\"#ffff00\").frame(width: 160, height: 60).keyframes(\(tracks), duration: 1).scrub(by: 0.5) }.frame(width: 200, height: 100)", at: 0)
        }
        let letters = "text: [\"MMMM\", \"WWWW\"]", hidden = try drawn("iiii", "opacity: [0, 0]")
        let stage = try stage("VStack { Text(\"iiii\").font(24).frame(width: 160, height: 60) }")
        stage.frame(0)
        let element = try XCTUnwrap(stage.session.runtime.root.children.first)
        let placed = stage.painter.type.placed(element)
        let edge = try XCTUnwrap(placed.rects(0..<2).last).maxX
        let half = "maskRect: [[0, 0, \(edge), 60], [0, 0, \(edge), 60]]"
        XCTAssertEqual(try drawn("iiii", letters + ", reveal: [0, 4]"), try drawn("iiii", letters + ", " + half))
        XCTAssertNotEqual(try drawn("iiii", letters + ", reveal: [0, 4]"), try drawn("iiii", "reveal: [0, 4]"))
        XCTAssertNotEqual(try drawn("", letters), hidden)
        XCTAssertEqual(try drawn("", letters + ", reveal: [0, 4]"), hidden)
    }
}
