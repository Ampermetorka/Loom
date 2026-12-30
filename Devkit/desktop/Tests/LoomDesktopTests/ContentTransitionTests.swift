@testable import LoomDesktop
@testable import LoomRenderer
import LoomCore
import XCTest
import CLoomHost

func paintedImages(_ names: [String], _ draw: () throws -> Void) rethrows -> [Drawn] {
    for (index, name) in names.enumerated() { loom_host_watch_image(UInt32(index + 1), name) }
    defer { loom_host_watch_image(0, "") }
    try draw()
    return (0..<UInt32.max).lazy.map(loom_host_painted_image).prefix { $0.tag != 0 }.map {
        Drawn(name: names[Int($0.tag) - 1], alpha: $0.alpha, rect: CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height))
    }
}

final class ContentTransitionTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 200, height: 100) }

    private final class Stage: PaintStage {
        init(_ source: String, line: UInt = #line) throws {
            try super.init(source, CGSize(width: 200, height: 100), paper: .clear, trust: .app, visibleRowsOnly: true)
            XCTAssertNil(frame(0), line: line)
        }
    }

    private func replay(_ source: String, _ steps: (Double, [String: Value])...) throws -> Data {
        let stage = try Stage(source)
        return try captureData(stage.size, frame: { _ in stage.frame(stage.time) }, step: { index in
            guard index < steps.count else { return false }
            let (time, changes) = steps[index]
            stage.time = time
            for (name, value) in changes { stage.set(name, value) }
            return true
        })
    }

    func testACounterStaysOnOneWholeLine() throws {
        func size(_ modifiers: String, width: Int = 40) throws -> CGSize {
            let stage = try Stage("ZStack { VStack { Text(\"1234 5678 9012 3456\")\(modifiers) }.frame(width: \(width)) }")
            var text: Element?
            stage.session.runtime.root.forEachDescendant { if $0.kind == .text { text = $0 } }
            let placed = stage.painter.type.placed(try XCTUnwrap(text))
            XCTAssertEqual(placed.string, "1234 5678 9012 3456")
            return placed.block.size
        }
        let line = try size(".counter()", width: 200)
        for modifiers in [".counter()", ".counter().lineLimit(1)", ".counter().lineLimit(3)"] {
            XCTAssertEqual(try size(modifiers), line, modifiers)
        }
        XCTAssertGreaterThan(try size("").height, line.height)
    }

    func testAnEmptyCounterIsEmpty() throws {
        let stage = try Stage("VStack { Text(\"\").counter() }")
        var text: Element?
        stage.session.runtime.root.forEachDescendant { if $0.kind == .text { text = $0 } }
        XCTAssertEqual(stage.painter.type.placed(try XCTUnwrap(text)).string, "")
        let screen = try open("VStack { Text(\"\").counter() }")
        XCTAssertEqual(screen.accessNodes().count, 0)
    }

    private func swapPicture(_ view: String, from text: String = "one", _ steps: Options.Step...) throws -> Data {
        let stage = try Stage("state text = \"\(text)\"\non turn(value) { text = value }\n\(view)")
        let previous = Desktop.ahead
        Desktop.ahead = 0
        defer { Desktop.ahead = previous }
        stage.screen.background = Ink(1, 1, 1)
        return try pictureData(stage.screen, ["--scale", "1"], steps: steps)
    }

    func testAChangeDuringASwapStartsAgainFromTheLastText() throws {
        let view = "VStack { Text(text).contentTransition(\"fade\") }"
        let one = try swapPicture(view)
        XCTAssertEqual(try swapPicture(view, .wait(1), .handle("turn", ["two"])), one)
        XCTAssertNotEqual(try swapPicture(view, .wait(1), .handle("turn", ["two"]), .wait(0.1)), one)
        let two = try swapPicture(view, from: "two", .wait(1.1))
        XCTAssertEqual(try swapPicture(view, .wait(1), .handle("turn", ["two"]), .wait(0.1), .handle("turn", ["three"])), two)
    }

    func testAConditionalTransitionKnowsTheTextShownBeforeIt() throws {
        let stage = try Stage("state text = \"one\"\nstate moves = false\nVStack { Text(text).contentTransition(moves ? \"push\" : \"\") }")
        stage.set("text", "two")
        let two = try stage.shot(1)
        stage.set("text", "three")
        stage.set("moves", true)
        XCTAssertEqual(try stage.shot(2), two)
    }

    func testAChangedTextTakesItsWholeViewAlong() throws {
        for modifiers in [
            "", ##".background("#d0e0ff").cornerRadius(6).border(on ? "#2e7d32" : "#ff3b30", 2)"##, ##".shadow(color: "#ff0000", radius: 3, x: 0, y: 2, opacity: 1)"##, ".rotation(30)", ".scale(1.5)", ".opacity(0.5)",
            ##".foreground(on ? "#ff3b30" : "#34c759")"##, ".offset(x: on ? 20 : -20)",
        ] {
            for (name, progress) in [("push", 0.25), ("pushUp", 0.75)] {
                let transition = try XCTUnwrap(LoomContentTransition.text(name, from: "One", to: "Two", reducesMotion: false))
                try SwapPicture.assertMoves("Text(on ? \"Two\" : \"One\").fontSize(16).frame(width: 40, height: 24)\(modifiers).contentTransition(\"\(name)\")", transition, by: CGSize(width: 40, height: 24), at: progress)
            }
        }
    }

    func testAChangedTextLeavesFromItsOldPlaceInARowThatGrows() throws {
        for name in ["push", "pushUp"] {
            let transition = try XCTUnwrap(LoomContentTransition.text(name, from: "One", to: "Two", reducesMotion: false))
            let row = "HStack(spacing: 0) { Text(on ? \"Two\" : \"One\").fontSize(16).frame(width: 40, height: 24).contentTransition(\"\(name)\") Rect().fill(\"#ffffff00\").frame(width: on ? 50 : 10, height: 10) }"
            try SwapPicture.assertMoves(row, transition, by: CGSize(width: 40, height: 24), at: 0.75)
        }
    }

    func testAChangedTextLeavesAsItLookedLast() throws {
        let source = """
        state text = "one"
        state lead = 0
        state tone = 1.0
        state ink = "#ff0000"
        VStack(align: .start) { HStack(spacing: 0) { Rect().frame(width: lead, height: 10) HStack { Text(text).foreground(ink).opacity(tone).contentTransition("push") } } }.fillWidth()
        """
        for (name, value) in [("lead", 30), ("tone", 0.5), ("ink", "#00ff00")] as [(String, Value)] {
            let previous = try replay(source, (1, [name: value]))
            let changed = try replay(source, (1, [name: value]), (2, ["text": "two", "lead": 60, "tone": 0.25, "ink": "#0000ff"]))
            XCTAssertEqual(changed, previous, name)
        }
    }

    func testAnEmptiedTextFadesInItsPlace() throws {
        let transition = try XCTUnwrap(LoomContentTransition.text("push", from: "One", to: "", reducesMotion: false))
        try SwapPicture.assertMoves(#"Text(on ? "" : "One").fontSize(16).frame(width: 40, height: 24).contentTransition("push")"#, transition, by: CGSize(width: 40, height: 0), at: 0.75)
    }

    func testAFadeMixesBothPictures() throws {
        let fade = try XCTUnwrap(LoomContentTransition.text("fade", from: "a", to: "b", reducesMotion: false))
        for (old, new, modifiers) in [("Total 124", "Total 125", ""), ("One", "Eleven", ##".padding(6).background(on ? "#ffd0d0" : "#d0e0ff")"##), ("One", "", "")] {
            try SwapPicture.assertMixes("Text(on ? \"\(new)\" : \"\(old)\").fontSize(16)\(modifiers).contentTransition(\"fade\")", fade)
        }
        let crossfade = try XCTUnwrap(LoomContentTransition.image(0.4, from: .plain, to: .plain, hosted: false))
        try SwapPicture.assertMixes(##"Image(on ? "new" : "old").frame(width: 40, height: 40).background("#d0e0ff").crossfade(0.4, hosted: true)"##, crossfade)
    }

    func testATextThatIsDrawnTwiceKeepsItsSwap() throws {
        let view = "VStack { VStack { Text(text).contentTransition(\"push\") }.replicate(2, x: 40) }"
        let one = try swapPicture(view)
        XCTAssertEqual(try swapPicture(view, .wait(1), .handle("turn", ["two"])), one)
        XCTAssertNotEqual(try swapPicture(view, .wait(1), .handle("turn", ["two"]), .wait(0.1)), one)
    }

    func testTextThatWasNotOnTheScreenDoesNotAnimate() throws {
        let stage = try Stage("state n = 1\nstate shown = true\nVStack { Text(\"\\(n)\").counter().opacity(shown ? 1 : 0) }")
        stage.set("shown", false)
        XCTAssertNil(stage.frame(1))
        stage.set("n", 2)
        stage.set("shown", true)
        XCTAssertNil(stage.frame(2))
    }

    private func layers(_ screen: Screen, at time: Double) -> [Drawn] {
        paintedImages(["a", "b", "wide", "tall"]) { screen.frame(screen.initialSize, scale: 1, time: time) }
            .map { Drawn(name: $0.name, alpha: ($0.alpha * 100).rounded() / 100, rect: CGRect(origin: .zero, size: $0.rect.size)) }
    }

    private func image(repeated: Bool = false) throws -> Screen {
        let image = #"Image(on ? "b" : "a").crossfade(0.3, hosted: true).frame(width: 20, height: 20)"#
        let view = repeated ? "VStack { \(image) }.replicate(2, x: 30)" : image
        let screen = try make("state on = false\nVStack { \(view) }")
        screen.images.wear(icons: nil, pictures: { ($0 == "a" ? [255, 0, 0, 255] : [0, 0, 255, 255], 1, 1) })
        return screen
    }

    func testAnImageFadesToItsNewName() throws {
        let screen = try image()
        func painted(at time: Double) -> [String] { layers(screen, at: time).map { "\($0.name) \($0.alpha)" } }
        XCTAssertEqual(painted(at: 0), ["a 1.0"])
        screen.show(["on": true])
        XCTAssertEqual(painted(at: 1), ["a 1.0"])
        XCTAssertEqual(painted(at: 1.075), ["a 1.0", "b 1.0"])
        screen.show(["on": false])
        XCTAssertEqual(painted(at: 1.075), ["b 1.0"])
        XCTAssertEqual(painted(at: 1.195), ["b 1.0", "a 1.0"])
        XCTAssertEqual(painted(at: 1.5), ["a 1.0"])
    }

    func testAnImageThatIsDrawnTwiceKeepsItsFade() throws {
        let screen = try image(repeated: true)
        _ = layers(screen, at: 0)
        screen.show(["on": true])
        _ = layers(screen, at: 1)
        XCTAssertEqual(layers(screen, at: 1.1).map(\.name), ["a", "b", "a", "b"])
    }

    func testCrossfadingSymbolsKeepTheirOwnSize() throws {
        let folder = try temporaryFolder()
        for (name, width, height) in [("wide", 24, 12), ("tall", 12, 24)] {
            let svg = "<svg width=\"\(width)\" height=\"\(height)\" viewBox=\"0 0 \(width) \(height)\"><path d=\"M0 0H\(width)V\(height)H0Z\" fill=\"#00aa44\"/></svg>"
            try Data(svg.utf8).write(to: folder.appendingPathComponent("\(name).svg"))
        }
        let page = folder.appendingPathComponent("page.loom")
        let source = """
        state tall = false
        ZStack { Image(tall ? "tall" : "wide").symbol(size: 12).frame(width: 40, height: 40).crossfade(0.3) }
        """
        try Data(source.utf8).write(to: page)
        let screen = try Screen(Options([page.path, "--icons", folder.path, "--size", "60,60"]))
        let wide = Drawn(name: "wide", alpha: 1, rect: CGRect(x: 0, y: 0, width: 12, height: 6))
        let tall = Drawn(name: "tall", alpha: 1, rect: CGRect(x: 0, y: 0, width: 6, height: 12))
        XCTAssertEqual(layers(screen, at: 0), [wide])
        screen.show(["tall": true])
        XCTAssertEqual(layers(screen, at: 1), [wide])
        XCTAssertEqual(layers(screen, at: 1.15), [wide, tall])
        XCTAssertEqual(layers(screen, at: 1.4), [tall])
    }

    func testLayoutAndAccessibilityUseTheNewTextAtOnce() throws {
        let screen = try open("state text = \"one\"\nVStack { Text(text).contentTransition(\"push\").frame(width: 200, height: 100) }")
        screen.show(["text": "two"])
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(screen.accessNodes().map(\.label), ["two"])
        let hit = try XCTUnwrap(screen.hit(CGPoint(x: 100, y: 50)) { $0.kind == .text })
        XCTAssertEqual(screen.type.placed(hit.element).string, "two")
    }
}
