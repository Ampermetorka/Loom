@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

extension Screen {
    @discardableResult
    func draw(_ time: Double, _ changes: [String: Value] = [:], in viewport: CGSize? = nil) -> Double? {
        show(changes)
        frame(viewport ?? size, scale: 1, time: time)
        return hostedPage?.nextWake
    }
    func look(_ id: String) throws -> RustHostedPage.Presentation { try XCTUnwrap(hostedPage?.presentation(id), id) }
    @discardableResult
    func paint(_ time: Double, _ changes: [String: Value] = [:], turning: Bool = false) throws -> (look: RustHostedPage.Presentation, wake: Double?) {
        if turning { XCTAssertTrue(send("turn")) }
        let wake = draw(time, changes)
        return (try look("box"), wake)
    }
    func show(_ rows: [Int]) { runtime.set("rows", .list(rows.map(Value.int))) }
    func scroll(_ e: Element, to offset: CGFloat) { apply(offset, to: e) }
}

final class AnimationTests: ScreenTestCase {
    private func face(_ screen: Screen) throws -> CGRect {
        let picture = try XCTUnwrap(screen.hostedPage?.presentedArt()?.first { $0.name == "face" })
        return picture.place.bounds(CGRect(origin: .zero, size: picture.size))
    }

    #if !os(Android)
    private func shot(_ source: String, wait: String? = nil) throws -> Data {
        try pictureData(source, CGSize(width: 120, height: 120), ["--scale", "1"] + (wait.map { ["--wait", $0] } ?? []))
    }

    func testStrokeKeyframesAnimateSvgPaths() throws {
        let svg = ##"<svg viewBox="0 0 100 100"><path d="M10 80 L40 20 L60 70 L90 20" fill="none" stroke="#000000" stroke-width="6"/></svg>"##
        let dashedSvg = ##"<svg viewBox="0 0 100 100"><path d="M10 50 L90 50" fill="none" stroke="#000000" stroke-width="6" stroke-dasharray="16 10"/></svg>"##
        let drawDoc = "VStack { Svg(\"\"\"" + svg + "\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes(strokeEnd: [0, 1], duration: 1, curve: \"linear\") }.fillWidth().fillHeight().background(\"#ffffff\")"
        let f1 = try shot(drawDoc, wait: "0.25"), f2 = try shot(drawDoc, wait: "0.5"), f3 = try shot(drawDoc, wait: "0.75")
        XCTAssertNotEqual(f1, f2)
        XCTAssertNotEqual(f2, f3)
        XCTAssertNotEqual(f1, f3)

        let dashDoc = "VStack { Svg(\"\"\"" + dashedSvg + "\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes(lineDashPhase: [0, 26], duration: 1, curve: \"linear\") }.fillWidth().fillHeight().background(\"#ffffff\")"
        XCTAssertNotEqual(try shot(dashDoc, wait: "0.25"), try shot(dashDoc, wait: "0.75"))

        let widthDoc = "VStack { Svg(\"\"\"" + svg + "\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes(lineWidth: [2, 14], duration: 1, curve: \"linear\") }.fillWidth().fillHeight().background(\"#ffffff\")"
        XCTAssertNotEqual(try shot(widthDoc, wait: "0.25"), try shot(widthDoc, wait: "0.75"))
    }

    #endif

    func testThePaddingOfAPictureMovesWithTheAnimation() throws {
        let stage = try make("""
        state on = false
        ZStack(alignment: .topLeading) { Image("face").frame(width: 100, height: 60).padding(on ? 20 : 0).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight()
        """)
        stage.draw(0)
        XCTAssertNotNil(stage.draw(1, ["on": .bool(true)]))
        XCTAssertEqual(try face(stage), CGRect(x: 0, y: 0, width: 100, height: 60))
        stage.draw(1.5)
        XCTAssertEqual(try face(stage), CGRect(x: 10, y: 10, width: 80, height: 40))
        XCTAssertNil(stage.draw(2))
        XCTAssertEqual(try face(stage), CGRect(x: 20, y: 20, width: 60, height: 20))
    }

    func testATurnedPictureDoesNotJumpWhenItsPaddingStartsToChange() throws {
        let stage = try make("""
        state on = false
        ZStack(alignment: .topLeading) { Image("face").frame(width: 100, height: 60).padding(leading: on ? 40 : 0).rotation(180).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight()
        """)
        for (time, on, left) in [(0, false, 0), (1, true, 0), (1.5, true, 20), (2, true, 40)] as [(Double, Bool, CGFloat)] {
            stage.draw(time, ["on": .bool(on)])
            XCTAssertEqual(try face(stage).minX, left, accuracy: 0.001, "\(time)")
            XCTAssertEqual(try face(stage).maxX, 100, accuracy: 0.001, "\(time)")
        }
    }

    private static let turns = "state on = false\nstate gone = false\non turn() { withAnimation(1) { on = !on } }\n"

    private func requests(_ stage: Screen, _ draw: () throws -> Void) rethrows -> [String: CGSize] {
        var asked: [String: CGSize] = [:]
        stage.images.host = { name, size in asked[name] = size; return HostPicture(id: 0) }
        try draw()
        return asked
    }

    func testAPictureIsAskedForInItsLastSizeWhileItsViewResizes() throws {
        let stage = try make(Self.turns + """
        ZStack(alignment: .topLeading) {
            Image("image").padding(h: 6, v: 2).frame(width: on ? 160 : 40, height: 40).id("box")
            Media("media").padding(4).frame(width: 60, height: on ? 30 : 90)
        }.fillWidth().fillHeight()
        """)
        for start in [1.0, 5.0] {
            let before = requests(stage) { stage.draw(start) }
            XCTAssertEqual(before.count, 2)
            let during = try [requests(stage) { try stage.paint(start + 1, turning: true) }] + [0.25, 0.5, 0.9].map { step in try requests(stage) { try stage.paint(start + 1 + step) } }
            let width = try stage.paint(start + 1.95).look.frame.width
            XCTAssertTrue(width > 28 && width < 148)
            let last = requests(stage) { stage.draw(start + 3) }
            XCTAssertNotEqual(before["image"], last["image"])
            XCTAssertNotEqual(before["media"], last["media"])
            for step in during { XCTAssertEqual(step, last) }
        }
    }

    func testAPictureIsNotAskedForInASizeThatWillNotBeSeen() throws {
        let stage = try make(Self.turns + """
        ZStack(alignment: .topLeading) {
            Image("leaves").padding(h: 6, v: 2).frame(width: on ? 80 : 40, height: 40).cornerRadius(on ? 8 : 2).margin(leading: on ? 400 : 0)
            Media("scrolls").frame(width: on ? 90 : 60, height: 30).offset(y: on ? -300 : 20)
            Image("stays").frame(width: on ? 80 : 40, height: 40).margin(leading: on ? 230 : 0)
        }.fillWidth().fillHeight()
        """)
        func widths(_ draw: () -> Void) -> [String: CGFloat] { requests(stage, draw).mapValues(\.width) }
        let small: [String: CGFloat] = ["leaves": 28, "scrolls": 60, "stays": 40]
        XCTAssertEqual(widths { stage.draw(0) }, small)
        XCTAssertTrue(stage.send("turn"))
        for time in [1, 1.05, 1.1] { XCTAssertEqual(widths { stage.draw(time) }, ["leaves": 28, "scrolls": 60, "stays": 80]) }
        XCTAssertEqual(widths { stage.draw(3) }, ["stays": 80])
        XCTAssertEqual(widths { stage.draw(4, in: CGSize(width: 500, height: 200)) }, ["leaves": 68, "stays": 80])
        XCTAssertTrue(stage.send("turn"))
        stage.draw(5, in: CGSize(width: 200, height: 200))
        for time in [5.9, 7] { XCTAssertEqual(widths { stage.draw(time) }, small) }
    }

    private func picture(_ view: String, _ steps: [String]) throws -> Data {
        return try pictureData("state on = false\n\(view).onTap { on = true }", CGSize(width: 100, height: 100), steps)
    }

    func testAPictureShowsTheMiddleOfAChangedShape() throws {
        let click = ["--click", "50,50"]
        for (view, side) in [
            (##"Path(on ? "M0 0 H100 V90 H0 Z" : "M0 0 H100 V10 H0 Z").contentMode("original").fill("#ff0000")"##, 100),
            (##"Path("M0 50 H100").contentMode("original").border("#ff0000", 8).stroke(end: on ? 1 : 0)"##, 100),
            (##"Svg("""<svg viewBox="0 0 100 100"><g opacity="0.5"><path d="M0 50 H100" stroke="#ff0000" stroke-width="8"/><path d="M50 0 V100" stroke="#ff0000" stroke-width="8"/></g></svg>""").stroke(end: on ? 1 : 0)"##, 100),
            (##"Svg("""<svg viewBox="0 0 100 100"><path d="M0 50 H100" stroke="#ff0000" stroke-width="8"/></svg>""").stroke(end: on ? 1 : 0)"##, 100),
            (##"Rect().fill("#0000ff").border("#ff0000", top: on ? 80 : 10)"##, 100),
            (##"Rect().fill("#0000ff").shadow(color: "#ff0000", radius: on ? 24 : 2, y: 0, opacity: 1)"##, 60),
            (##"Text("Glow").shadow(color: "#ff0000", radius: 2, y: on ? 24 : 2, opacity: 1, path: false)"##, 60),
            (##"Text("Glow").shadowStyle(on ? null : ["color": "#ff0000", "radius": 2, "y": 24, "opacity": 1, "path": false])"##, 60),
            (##"Path("M0 60 L30 0 L60 60 Z").fill("#0000ff").shadow(color: "#ff0000", radius: on ? 24 : 2, y: 0, opacity: 1)"##, 60)
        ] {
            func scene(_ animation: String) -> String { "ZStack { \(view).frame(width: \(side), height: \(side))\(animation) }" }
            let still = scene(""), moving = scene(".animation(duration: 10, curve: \"linear\")")
            let old = try picture(moving, []), middle = try picture(moving, click + ["--wait", "5"]), new = try picture(moving, click + ["--wait", "11"])
            XCTAssertEqual(old, try picture(still, []), view)
            XCTAssertEqual(new, try picture(still, click), view)
            XCTAssertEqual(Set([old, middle, new]).count, 3, view)
        }
    }
}
