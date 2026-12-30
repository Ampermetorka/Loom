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
    private final class Stage: PaintStage {
        init(_ source: String) throws { try super.init(source, CGSize(width: 200, height: 200), paper: Ink(1, 1, 1), follows: true) }

        @discardableResult
        func draw(_ time: Double, _ changes: [String: Value] = [:]) -> Double? { frame(time, changes) }

        @discardableResult
        func paint(_ time: Double, _ changes: [String: Value] = [:]) throws -> (look: Shown, wake: Double?) {
            let wake = draw(time, changes)
            return (painter.shown(try XCTUnwrap(find("box"))).look, wake)
        }
    }

    private func box(_ modifiers: String, state: String = "state on = false") throws -> Stage {
        try Stage("\(state)\nZStack(alignment: .topLeading) { Rect().fill(\"#ff0000\").frame(width: 40, height: 40)\(modifiers).id(\"box\") }.fillWidth().fillHeight()")
    }

    func testAnElementAtRestStillMovesAndIsForgottenOnceItIsGone() throws {
        let stage = try box(".offset(x: on ? 100 : 0).animation(\"linear\", duration: 1).hidden(gone)", state: "state on = false\nstate gone = false")
        for time in 0..<4 { XCTAssertNil(stage.draw(Double(time))) }
        XCTAssertNotNil(stage.draw(4, ["on": true]))
        XCTAssertEqual(try stage.paint(4.5).look.turn.x, 50, accuracy: 0.01)
        for time in 6..<9 { XCTAssertNil(stage.draw(Double(time))) }
        XCTAssertEqual(try stage.paint(9).look.turn.x, 100, accuracy: 0.01)
        stage.draw(10, ["gone": true])
        stage.draw(11, ["on": false])
        XCTAssertNil(stage.draw(12, ["gone": false]))
        XCTAssertEqual(try stage.paint(12).look.turn.x, 0, accuracy: 0.01)
    }

    func testCulledStationaryVisualKeyframesSleepUntilRevealed() throws {
        for track in ["opacity: [1, 0]", "maskRect: [[0, 0, 40, 40], [0, 0, 0, 0]]"] {
            let stage = try box("""
                .offset(x: on ? 0 : 400).keyframes(\(track), duration: 1, curve: "linear", repeat: true)
                """)
            XCTAssertNil(stage.draw(0), track)
            XCTAssertNil(stage.draw(0.25), track)
            let revealed = try stage.paint(0.5, ["on": .bool(true)])
            XCTAssertNotNil(revealed.wake, track)
            if track.hasPrefix("opacity") {
                XCTAssertEqual(revealed.look.opacity, 0.5, accuracy: 0.01)
            } else {
                XCTAssertEqual(revealed.look.rectMask?.rect, CGRect(x: 0, y: 0, width: 20, height: 20))
            }
        }
    }

    func testCulledEndlessRotationSleepsUntilRevealedAtTheAngleOfTheTime() throws {
        let stage = try box("""
            .offset(x: on ? 0 : 400).keyframes(rotation: [0, 360], duration: 1, curve: "linear", repeat: true)
            """)
        XCTAssertNil(stage.draw(0))
        XCTAssertNil(stage.draw(0.25))
        let revealed = try stage.paint(1.25, ["on": .bool(true)])
        XCTAssertNotNil(revealed.wake)
        XCTAssertEqual(revealed.look.turn.angle, 90, accuracy: 0.01)
    }

    func testACulledRotationKeepsWakingWhereItCanStillComeIntoView() throws {
        let arm = try Stage("""
            ZStack(alignment: .topLeading) { Rect().fill("#ff0000").frame(width: 300, height: 10).anchor(x: 0, y: 0.5).offset(x: 350)
                .keyframes(rotation: [0, 360], duration: 4, curve: "linear", repeat: true).id("box") }.fillWidth().fillHeight()
            """)
        XCTAssertNotNil(arm.draw(0))
        XCTAssertNotNil(arm.draw(1))
        let once = try box(#".offset(x: 400).keyframes(rotation: [0, 360], duration: 1, curve: "linear")"#)
        XCTAssertNotNil(once.draw(0))
        let travelling = try box(#".keyframes(x: [400, 0], rotation: [0, 360], duration: 1, curve: "linear", repeat: true)"#)
        XCTAssertNotNil(travelling.draw(0))
    }

    func testKeyframesSleepWhileTheyHoldAValue() throws {
        let shine = try box(#".keyframes(x: [0, 40, 40], times: [0, 0.35, 1], duration: 2, curve: "linear", repeat: true)"#)
        for (time, wake) in [(0, 1.0 / 60), (0.5, 1.0 / 60), (0.75, 1.25), (1.9, 0.1), (1.99, 1.0 / 60), (2, 1.0 / 60), (3, 1)] {
            XCTAssertEqual(try XCTUnwrap(shine.draw(time)), wake, accuracy: 1e-9, "\(time)")
        }
        let still = try box(".keyframes(shadowOpacity: [0, 0, 0], duration: 0.7, delay: 0.1).shadow(radius: 3)")
        XCTAssertEqual(try XCTUnwrap(still.draw(0)), 0.8, accuracy: 1e-9)
        XCTAssertNil(still.draw(0.8))
    }

    func testASleepingAnimationShowsEveryChange() throws {
        let animations: [(modifiers: String, frames: ClosedRange<Int>)] = [
            (#".keyframes(x: [0, 40, 40], times: [0, 0.35, 1], duration: 2, repeat: true, curves: ["easeOut", "linear"])"#, 80...100),
            (#".keyframes(x: [0, 0, 40, 40, 0], opacity: [1, 0.2, 0.2, 0.2, 1], times: [0, 0.2, 0.4, 0.8, 1], duration: 1.5, repeat: true)"#, 120...160),
            (#".keyframes(width: [40, 40], duration: 0.8, repeat: true)"#, 5...7),
            (#".keyframes(y: [0, 0, 20], times: [0, 0.5, 1], duration: 1, delay: 0.5)"#, 30...36),
            (#".keyframes(x: [0, 30, 30], duration: 1, repeat: true, autoreverse: true)"#, 240...240),
            (#".offset(x: on ? 30 : 0).animation("linear", duration: 1).keyframes(opacity: [1, 1], duration: 2, repeat: true)"#, 60...66),
            (#".gradient(type: "conic", colors: ["red", "blue"]).keyframes(startAngle: [0, 360], opacity: [1, 1], duration: 1, repeat: true)"#, 240...240),
            (#".keyframes(background: ["red", "blue"], opacity: [1, 1], duration: 1, repeat: true)"#, 240...240),
            (#".keyframes(maskRect: [[0, 0, 40, 40], [0, 0, 0, 0]], opacity: [1, 1], duration: 1, repeat: true)"#, 240...240),
            (#".keyframes(opacity: [1, 1], events: [["at": 0.5, "name": "half"]], duration: 1, repeat: true)"#, 240...240)
        ]
        for (modifiers, frames) in animations {
            let steady = try box(modifiers), sleeping = try box(modifiers)
            var due = 0.0, shown: Shown?, drawn = 0
            for step in 0..<240 {
                let time = Double(step) / 60, changes: [String: Value] = step == 60 ? ["on": .bool(true)] : [:]
                let look = try steady.paint(time, changes).look
                if time > due - 1e-6 || !changes.isEmpty {
                    let frame = try sleeping.paint(time, changes)
                    (shown, due) = (frame.look, time + (frame.wake ?? .infinity))
                    drawn += 1
                }
                XCTAssertEqual(try "\(XCTUnwrap(shown))", "\(look)", "\(modifiers) at \(time)")
            }
            XCTAssertTrue(frames.contains(drawn), "\(modifiers) took \(drawn) frames")
        }
    }

    func testVisibleKeyframesWakeFromZeroOpacityAndAMovingLeafWakesOutside() throws {
        let visible = try box(".keyframes(opacity: [0, 1], duration: 1)")
        XCTAssertNotNil(visible.draw(0))
        XCTAssertNotNil(visible.draw(0.5))

        let moving = try box(#".keyframes(x: [400, 0], duration: 1, curve: "linear")"#)
        let outside = try moving.paint(0)
        XCTAssertEqual(outside.look.turn.x, 400, accuracy: 0.01)
        XCTAssertNotNil(outside.wake)
        let inside = try moving.paint(0.75)
        XCTAssertEqual(inside.look.turn.x, 100, accuracy: 0.01)
        XCTAssertNotNil(inside.wake)
    }

    func testPlayedKeyframesRestUntilTheyRestart() throws {
        let stage = try box(".keyframes(opacity: [1, 0, 1], duration: 1, restart: n)", state: "state n = 0")
        XCTAssertNotNil(stage.draw(0))
        XCTAssertEqual(try stage.paint(0.5).look.opacity, 0, accuracy: 0.01)
        for time in 2..<5 { XCTAssertNil(stage.draw(Double(time))) }
        XCTAssertNotNil(stage.draw(5, ["n": 1]))
        XCTAssertEqual(try stage.paint(5.5).look.opacity, 0, accuracy: 0.01)
        XCTAssertNil(stage.draw(7))
    }

    #if !os(Android)
    func testEffectKeyframesClampAndRespectReducedMotion() throws {
        let stage = try box(#".shadow(radius: 3).keyframes(blur: [-10, 300], shadowOpacity: [0, 3], width: [40, -60], duration: 1, curve: "linear").scrub(by: 0.5)"#)
        let sample = try stage.paint(2)
        XCTAssertEqual(try box(".keyframes(blur: [12, 0], duration: 1, curve: [0.3, 4, 0.7, 1]).scrub(by: 0.5)").paint(2).look.blur, 0)
        XCTAssertEqual(sample.look.blur, 100)
        XCTAssertEqual(sample.look.shadowOpacity, 1)
        XCTAssertEqual(sample.look.frame.width, 0)
        XCTAssertNil(sample.wake)
        stage.painter.reducesMotion = true
        let reduced = try stage.paint(3)
        XCTAssertNil(reduced.look.blur)
        XCTAssertNil(reduced.look.shadowOpacity)
        XCTAssertEqual(reduced.look.frame.width, 40)
        XCTAssertNil(try box(".keyframes(shadowOpacity: [0, 1], duration: 1)").paint(2).wake)
    }

    func testMaskKeyframesFollowSizeShiftsAndInversion() throws {
        let stage = try box(#".keyframes(maskWidth: [-10, 40], maskHeight: [10, 30], maskX: [-8, 4], maskY: [2, 10], maskRadius: [1, 23], maskInvert: true, duration: 1, curve: "linear")"#)
        XCTAssertNotNil(try stage.paint(2).wake)
        let mask = try XCTUnwrap(stage.paint(2.5).look.revealMask)
        XCTAssertEqual(mask.rect, CGRect(x: 8, y: 16, width: 20, height: 20))
        XCTAssertEqual(mask.radius, 10)
        XCTAssertTrue(mask.inverted)
        let ended = try stage.paint(3.1)
        let held = try XCTUnwrap(ended.look.revealMask)
        XCTAssertEqual(held.rect, CGRect(x: 4, y: 15, width: 40, height: 30))
        XCTAssertEqual(held.radius, 15)
        XCTAssertTrue(held.inverted)
        XCTAssertNil(ended.wake)
        let toggled = try Stage("""
            state on = true
            ZStack {
                if on {
                    Rect().fill("#ee3333").frame(width: 100, height: 100).keyframes(maskWidth: [100, 40], maskHeight: [100, 40], duration: 0.4, curve: "linear").id("box")
                } else {
                    Rect().fill("#ee3333").frame(width: 100, height: 100).id("box")
                }
            }.fillWidth().fillHeight()
            """)
        _ = try toggled.paint(2)
        XCTAssertEqual(try toggled.paint(2.6).look.revealMask?.rect, CGRect(x: 30, y: 30, width: 40, height: 40))
        XCTAssertNil(try toggled.paint(2.6).wake)
        let cleared = try toggled.paint(3.0, ["on": .bool(false)])
        XCTAssertNil(cleared.look.revealMask)
    }

    func testTheCornersOfAKeyframeMaskHaveTheCurveOfTheDocument() throws {
        let plain = "", smooth = #".cornerRadius(8, curve: "continuous")"#
        let curves = [(plain, "", false), (plain, #", maskCurve: "continuous""#, true), (smooth, "", true), (smooth, #", maskCurve: "circular""#, false)]
        for (corners, curve, expected) in curves {
            let stage = try box("\(corners).keyframes(maskWidth: [40, 10], maskRadius: [4, 4], duration: 1\(curve))")
            for time in [2.0, 2.5, 4] {
                XCTAssertEqual(try stage.paint(time).look.revealMask?.isContinuous, expected, "\(corners)\(curve) \(time)")
            }
            stage.painter.reducesMotion = true
            XCTAssertEqual(try stage.paint(5).look.revealMask?.isContinuous, expected, "\(corners)\(curve) reduced")
        }
    }

    func testCornersThatMoveKeepTheirCurve() throws {
        for (curve, expected) in [("continuous", true), ("circular", false)] {
            let stage = try box(".cornerRadius(8, curve: \"\(curve)\").keyframes(cornerRadius: [0, 16], duration: 1, curve: \"linear\")")
            _ = try stage.paint(2)
            let moving = try stage.paint(2.5).look.radii, rest = try stage.paint(4).look.radii
            XCTAssertEqual([moving.tl, rest.tl], [8, 8])
            XCTAssertEqual([moving.isSmooth, rest.isSmooth], [expected, expected], curve)
        }
    }

    func testTheLastKeyframeMaskStaysWithReducedMotion() throws {
        let stage = try box(#".mask("").keyframes(maskWidth: on ? [40, 10] : [], maskHeight: on ? [40, 20] : [], duration: 1, curve: "linear")"#, state: "state on = true")
        XCTAssertNotNil(try stage.paint(2).wake)
        XCTAssertEqual(try stage.paint(2.5).look.revealMask?.rect, CGRect(x: 7.5, y: 5, width: 25, height: 30))
        stage.painter.reducesMotion = true
        for time in [2.6, 4] {
            let reduced = try stage.paint(time)
            XCTAssertEqual(reduced.look.revealMask?.rect, CGRect(x: 15, y: 10, width: 10, height: 20))
            XCTAssertNil(reduced.wake)
        }
        XCTAssertNil(try stage.paint(5, ["on": .bool(false)]).look.revealMask)
        let scrubbed = try box(".keyframes(maskWidth: [40, 10], duration: 1).scrub(by: 0.5)")
        scrubbed.painter.reducesMotion = true
        XCTAssertNil(try scrubbed.paint(1).look.revealMask)
    }

    private func shot(_ source: String, wait: String? = nil) throws -> Data {
        try pictureData(source, CGSize(width: 120, height: 120), ["--scale", "1"] + (wait.map { ["--wait", $0] } ?? []))
    }

    func testMaskKeyframesStayMaskedInShotAfterEnding() throws {
        let animated = try shot(##"ZStack { Rect().fill("#ee3333").frame(width: 100, height: 100).keyframes(maskWidth: [100, 40], maskHeight: [100, 40], duration: 0.4, curve: "linear") }.fillWidth().fillHeight().background("#ffffff")"##, wait: "0.5")
        let expected = try shot(##"ZStack { Rect().fill("#ee3333").frame(width: 40, height: 40) }.fillWidth().fillHeight().background("#ffffff")"##)
        let full = try shot(##"ZStack { Rect().fill("#ee3333").frame(width: 100, height: 100) }.fillWidth().fillHeight().background("#ffffff")"##)
        XCTAssertEqual(animated, expected)
        XCTAssertNotEqual(animated, full)
    }

    func testStrokeKeyframesAnimateDashedAndShapedBorders() throws {
        let dashed = try box(##".border("#000000", 6, dash: [30, 20]).keyframes(lineDashPhase: [0, 50], duration: 1, curve: "linear", repeat: true)"##)
        XCTAssertNotNil(try dashed.paint(2).wake)
        let midDash = try dashed.paint(2.5)
        XCTAssertEqual(try XCTUnwrap(midDash.look.dashPhase), 25, accuracy: 0.001)
        XCTAssertNotNil(midDash.wake)

        let shaped = try box(##".cornerRadius(topLeading: 40, bottomTrailing: 20).border("#000000", 6).keyframes(strokeStart: [0, 0.2], strokeEnd: [0, 1], lineWidth: [2, 10], duration: 1, curve: "linear")"##)
        XCTAssertNotNil(try shaped.paint(2).wake)
        let midShape = try shaped.paint(2.5)
        XCTAssertEqual(try XCTUnwrap(midShape.look.pathStroke).start, 0.1, accuracy: 0.001)
        XCTAssertEqual(try XCTUnwrap(midShape.look.pathStroke).end, 0.5, accuracy: 0.001)
        XCTAssertEqual(midShape.look.border, 6, accuracy: 0.001)

        let plain = try box(##".cornerRadius(12).border("#000000", 6).keyframes(strokeEnd: [0, 1], lineDashPhase: [0, 50], duration: 1, curve: "linear")"##)
        let plainMid = try plain.paint(2.5)
        XCTAssertNil(plainMid.look.pathStroke)
        XCTAssertNil(plainMid.look.dashPhase)
        XCTAssertNil(plainMid.wake)
    }

    func testStrokeKeyframesAnimateSvgPaths() throws {
        let svg = ##"<svg viewBox="0 0 100 100"><path d="M10 80 L40 20 L60 70 L90 20" fill="none" stroke="#000000" stroke-width="6"/></svg>"##
        let stage = try Stage("VStack { Svg(\"\"\"" + svg + "\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes(strokeStart: [0, 0.2], strokeEnd: [0, 1], lineWidth: [2, 10], duration: 1, curve: \"linear\").id(\"box\") }.fillWidth().fillHeight().background(\"#ffffff\")")
        XCTAssertNotNil(try stage.paint(2).wake)
        let middle = try stage.paint(2.5)
        XCTAssertEqual(try XCTUnwrap(middle.look.pathStroke).start, 0.1, accuracy: 0.001)
        XCTAssertEqual(try XCTUnwrap(middle.look.pathStroke).end, 0.5, accuracy: 0.001)
        XCTAssertEqual(try XCTUnwrap(middle.look.strokeWidth), 6, accuracy: 0.001)

        let dashedSvg = ##"<svg viewBox="0 0 100 100"><path d="M10 50 L90 50" fill="none" stroke="#000000" stroke-width="6" stroke-dasharray="16 10"/></svg>"##
        let dashStage = try Stage("VStack { Svg(\"\"\"" + dashedSvg + "\"\"\").stroke(start: 0, end: 1).frame(width: 100, height: 100).keyframes(lineDashPhase: [0, 26], duration: 1, curve: \"linear\").id(\"box\") }.fillWidth().fillHeight().background(\"#ffffff\")")
        _ = try dashStage.paint(2)
        XCTAssertEqual(try XCTUnwrap(dashStage.paint(2.5).look.dashPhase), 13, accuracy: 0.001)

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

    func testPathAndStrokeTracksMoveAPathMask() throws {
        let stage = try box(#".mask(path: "M0 20 H40", stroke: 4).keyframes(strokeEnd: [0, 1], lineWidth: [2, 10], path: ["M0 20 H40", "M0 30 H40"], duration: 1, curve: "linear")"#)
        XCTAssertNotNil(try stage.paint(2).wake)
        let half = try stage.paint(2.5).look, mask = try XCTUnwrap(half.pathMask)
        XCTAssertEqual(mask.trim, StrokeTrim(start: 0, end: 0.5))
        XCTAssertEqual(mask.width, 6)
        XCTAssertEqual(mask.path?.content.points, [0, 25, 40, 25])
        XCTAssertNil(half.pathFrame)
        let ended = try stage.paint(3.1)
        XCTAssertNil(ended.look.pathMask)
        XCTAssertNil(ended.wake)

        let late = try box(#".mask(on ? ["path": "M0 20 H40", "stroke": 4] : "").keyframes(strokeEnd: [0, 1], duration: 1, curve: "linear")"#)
        XCTAssertNil(try late.paint(2).wake)
        XCTAssertNotNil(try late.paint(5, ["on": true]).wake)
        XCTAssertEqual(try late.paint(5.5).look.pathMask?.trim, StrokeTrim(start: 0, end: 0.5))
        for track in [#"path: ["M0 20 H40", "M0 30 H40"]"#, "strokeStart: [0, 1]", "lineWidth: [2, 10]"] {
            let alone = try box(#".mask(path: "M0 20 H40", stroke: 4).keyframes(\#(track), duration: 1)"#)
            for time in [2, 2.9] { XCTAssertNotNil(try alone.paint(time).wake, track) }
            XCTAssertNil(try alone.paint(3.1).wake, track)
        }
    }

    func testARevealStepsThroughTheLettersAndStaysAtTheLast() throws {
        let stage = try Stage(#"state n = 5"# + "\n" + #"Text("Hello world").keyframes(reveal: [0, n], duration: 1, curve: "easeIn").id("box")"#)
        XCTAssertNotNil(try stage.paint(2).wake)
        XCTAssertEqual(try stage.paint(2.5).look.reveal?.count(of: 11), 3)
        XCTAssertNotNil(try stage.paint(2.9).wake)
        for time in [3.1, 4, 5] {
            let ended = try stage.paint(time)
            XCTAssertEqual(ended.look.reveal?.count(of: 11), 5)
            XCTAssertNil(ended.wake)
        }
        XCTAssertNotNil(try stage.paint(6, ["n": 11]).wake)
        XCTAssertEqual(try stage.paint(6.5).look.reveal?.count(of: 11), 6)
        for view in [#"Text("Hello").mask("circle")"#, #"Text("5").counter()"#] {
            let whole = try Stage(view + #".keyframes(reveal: [0, 5], duration: 1).id("box")"#).paint(2)
            XCTAssertNil(whole.look.reveal, view)
            XCTAssertNil(whole.wake, view)
        }

        func counts(_ from: Double, _ to: Double, _ total: Int, steps: Int) -> [Int] {
            (0..<steps).map { TextReveal(from: from, to: to, progress: (Double($0) + 0.5) / Double(steps)).count(of: total) }
        }
        XCTAssertEqual(counts(0, 4, 10, steps: 5), [0, 1, 2, 3, 4])
        XCTAssertEqual(counts(12, 7.6, 10, steps: 3), [10, 9, 8])
        XCTAssertEqual(counts(0, 2000, 1000, steps: 335).suffix(3), [996, 999, 1000])
    }

    func testATimelineMovesATextWhoseRevealHasEnded() throws {
        let stage = try Stage(#"""
        ZStack(alignment: .topLeading) {
            Text("Hello").keyframes(reveal: [0, 3], y: [0, 40], duration: 1, curve: "linear", since: 1, sampled: true).id("box")
        }.keyframes(sampled: true, timeline: ["since": 1, "from": 0, "to": 1, "duration": 4])
        """#)
        for (time, count, y) in [(1.5, 2, 5.0), (3, 3, 20), (4, 3, 30)] {
            let moving = try stage.paint(time)
            XCTAssertEqual(moving.look.reveal?.count(of: 5), count)
            XCTAssertEqual(moving.look.turn.y, y, accuracy: 1e-6)
            XCTAssertNotNil(moving.wake)
        }
        let ended = try stage.paint(5.1)
        XCTAssertEqual(ended.look.reveal?.count(of: 5), 3)
        XCTAssertEqual(ended.look.turn.y, 0)
        XCTAssertNil(ended.wake)
    }

    func testSizeKeyframesKeepTheLeadingEdgeOrExplicitAnchor() throws {
        for (anchor, dx, dy) in [("", 0.0, 0.0), (".anchor(.bottomTrailing)", 20.0, 10.0), (".anchor(.center)", 10.0, 5.0)] {
            let stage = try Stage("ZStack(alignment: .topLeading) { Rect().frame(width: 80, height: 40)" + anchor + #".keyframes(width: [80, 40], height: [40, 20], duration: 1, curve: "linear").id("box") }.fillWidth().fillHeight()"#)
            let first = try stage.paint(2)
            XCTAssertNotNil(first.wake)
            let middle = try stage.paint(2.5).look.frame
            XCTAssertEqual(middle, CGRect(x: first.look.frame.minX + dx, y: first.look.frame.minY + dy, width: 60, height: 30))
            let end = try stage.paint(3.1)
            XCTAssertNil(end.wake)
            XCTAssertEqual(end.look.frame, first.look.frame)
        }
    }

    func testOnlyConicGradientsScheduleAngleKeyframes() throws {
        let frames = ".keyframes(startAngle: [0, 3], duration: 1)"
        let stage = try box(##".gradient(type: "conic", colors: ["#ffffff", "#000000"])"## + frames)
        XCTAssertNotNil(try stage.paint(2).wake)
        XCTAssertNil(try stage.paint(3.1).wake)
        XCTAssertNil(try box(##".gradient(colors: ["#ffffff", "#000000"])"## + frames).paint(2).wake)
        XCTAssertNil(try box(frames).paint(2).wake)
    }
    #endif

    func testPathGeometryInterpolatesCurveControls() throws {
        let stage = try Stage(##"Path("M0 0 C0 20 60 40 80 40").frame(width: 80, height: 40).keyframes(path: ["M0 0 C0 20 60 40 80 40", "M0 0 C20 0 40 20 80 40"], duration: 1, curve: "linear").id("box")"##)
        _ = try stage.paint(2)
        let middle = try XCTUnwrap(stage.paint(2.5).look.pathFrame)
        XCTAssertEqual(middle.content.points, [0, 0, 10, 10, 50, 30, 80, 40])
        XCTAssertNil(try stage.paint(3.1).look.pathFrame)
    }

    func testAChangedPathMorphsIntoPlace() throws {
        func points(_ from: String, _ to: String, _ modifiers: String) throws -> [[Float]?] {
            let stage = try Stage("state on = false\nPath(on ? \"\(to)\" : \"\(from)\")\(modifiers).fill(\"#ff0000\").frame(width: 100, height: 100).id(\"box\")")
            _ = try stage.paint(2)
            _ = try stage.paint(3, ["on": .bool(true)])
            let middle = try stage.paint(3.5), end = try stage.paint(4.1)
            XCTAssertEqual(middle.wake != nil, middle.look.pathFrame != nil)
            XCTAssertNil(end.wake)
            return [middle.look.pathFrame?.content.points, end.look.pathFrame?.content.points]
        }
        let line = #".animation(duration: 1, curve: "linear")"#, small = "M0 0 L10 0 L10 10 Z", large = "M0 0 L100 0 L100 100 Z"
        XCTAssertEqual(try points(small, large, line + #".contentMode("original")"#), [[0, 0, 55, 0, 55, 55], nil])
        XCTAssertEqual(try points(small, large, line), [nil, nil])
        XCTAssertEqual(try points("M0 0 L10 0 L10 5 Z", large, line), [[0, 12.5, 100, 12.5, 100, 87.5], nil])
        XCTAssertEqual(try points(small, "M0 0 L10 0 L10 10 L0 10 Z", line), [nil, nil])
        XCTAssertEqual(try points(small, large, ""), [nil, nil])
    }

    func testAChangedStrokeGrowsAlongPathsAndDrawings() throws {
        let line = #".animation(duration: 1, curve: "linear")"#
        for shape in [##"Path("M0 0 H100").border("#ff0000", 2)"##, ##"Svg("""<svg viewBox="0 0 100 10"><path d="M0 5 H100" stroke="#ff0000"/></svg>""")"##] {
            let stage = try Stage("state on = false\n\(shape)\(line).stroke(start: on ? 0.5 : 0, end: on ? 1 : 0.25).frame(width: 100, height: 10).id(\"box\")")
            XCTAssertNil(try stage.paint(2).look.pathStroke)
            _ = try stage.paint(3, ["on": .bool(true)])
            let middle = try stage.paint(3.5), end = try stage.paint(4.1)
            XCTAssertNotNil(middle.wake)
            XCTAssertEqual(middle.look.pathStroke, StrokeTrim(start: 0.25, end: 0.625))
            XCTAssertNil(end.wake)
            XCTAssertNil(end.look.pathStroke)
        }
        let still = try Stage("state on = false\nRect()\(line).stroke(end: on ? 1 : 0.25).frame(width: 100, height: 10).id(\"box\")")
        _ = try still.paint(2)
        XCTAssertNil(try still.paint(3, ["on": .bool(true)]).wake)
    }

    func testABorderGrowsAndChangesSides() throws {
        func sides(_ border: String) throws -> [CGRect]? {
            let stage = try box(border + #".animation(duration: 1, curve: "linear")"#)
            _ = try stage.paint(2)
            _ = try stage.paint(3, ["on": .bool(true)])
            let middle = try stage.paint(3.5), end = try stage.paint(4.1)
            XCTAssertEqual(middle.wake != nil, middle.look.sides != nil)
            XCTAssertNil(end.wake)
            XCTAssertNil(end.look.sides)
            return middle.look.sides
        }
        func strip(_ x: Double, _ y: Double, _ width: Double, _ height: Double) -> CGRect { CGRect(x: x, y: y, width: width, height: height) }
        XCTAssertEqual(try sides(##".border("#000000", top: on ? 20 : 4, leading: 2)"##), [strip(0, 0, 40, 12), strip(0, 12, 2, 28)])
        XCTAssertEqual(try sides(##".border("#000000", top: on ? 0 : 4, bottom: on ? 8 : 0)"##), [strip(0, 16, 40, 6)])
        XCTAssertEqual(try sides(##".border("#000000", top: on ? 0 : 4, leading: on ? 0 : 2, bottom: on ? 4 : 0, trailing: on ? 2 : 0)"##), [strip(0, 18, 40, 4), strip(19, 2, 2, 36)])
        XCTAssertNil(try sides(##".border("#000000", top: 4, bottom: on ? 8 : 0)"##))
    }

    func testAShadowMovesGrowsAndFades() throws {
        func shadows(_ modifiers: String) throws -> [LoomShadowPlan?] {
            let stage = try box(modifiers + #"(duration: 1, curve: "linear")"#)
            _ = try stage.paint(2)
            _ = try stage.paint(3, ["on": .bool(true)])
            let middle = try stage.paint(3.5), end = try stage.paint(4.1)
            XCTAssertNotNil(middle.wake, modifiers)
            XCTAssertNil(end.wake, modifiers)
            return [middle.look.shadow, end.look.shadow]
        }
        let changed = ##".shadow(color: on ? "#ff0000" : "#000000", radius: on ? 12 : 4, x: on ? 8 : 0, y: on ? 6 : -2, opacity: on ? 0.75 : 0.25)"##
        let moved = try shadows(changed + ".animation")
        XCTAssertEqual(moved.map { $0?.radius }, [8, 12])
        XCTAssertEqual(moved.map { $0?.offset }, [CGSize(width: 4, height: 2), CGSize(width: 8, height: 6)])
        XCTAssertEqual(moved.map { $0?.opacity }, [0.5, 0.75])
        XCTAssertEqual(moved.map { $0?.color }, [ColorRef(string: "#ff0000"), ColorRef(string: "#ff0000")])
        let recolored = try shadows(changed + ".colorAnimation")
        XCTAssertEqual(recolored.map { $0?.radius }, [12, 12])
        XCTAssertEqual(recolored.map { $0?.opacity }, [0.5, 0.75])
        let shown = try shadows(".shadow(on ? 6 : 0).animation")
        XCTAssertEqual(shown.map { $0?.radius }, [6, 6])
        XCTAssertEqual(shown.map { $0?.opacity }, [0.09, 0.18])
        let hidden = try shadows(".shadow(on ? 0 : 6).animation")
        XCTAssertEqual(hidden.map { $0?.radius }, [6, nil])
        XCTAssertEqual(hidden.map { $0?.opacity }, [0.09, nil])
    }

    func testPathGeometryUpdatesGlassWithoutRefitting() throws {
        let a = try XCTUnwrap(PathFrame("M0 0 H80 V40 Z"))
        let b = try XCTUnwrap(PathFrame("M0 0 H40 V40 Z"))
        let bounds = CGRect(x: 10, y: 20, width: 160, height: 80)
        let original = try XCTUnwrap(GlassPath(a.content, a.node, into: bounds))
        let changed = try XCTUnwrap(GlassPath(a.content, a.node, into: bounds, frame: b))
        XCTAssertEqual(changed.box, CGRect(x: 10, y: 20, width: 80, height: 80))
        XCTAssertNotEqual(GlassKey(numbers: [], text: [], paths: [original]), GlassKey(numbers: [], text: [], paths: [changed]))
    }

    func testPathGeometrySchedulesOnlyDrawableFrames() throws {
        let frames = ##".keyframes(path: ["M0 0 H100", "M0 0 H50"], duration: 1, curve: "linear")"##
        let stage = try Stage(##"Path("M0 0 H100").frame(width: 100, height: 40).border("#ff0000", 2)"## + frames + #".id("box")"#)
        XCTAssertNotNil(try stage.paint(2).wake)
        XCTAssertNil(try stage.paint(3.1).wake)
        XCTAssertNil(try box(frames).paint(2).wake)
        let invalid = try Stage(##"Path("M0 0 H100").keyframes(path: ["M0 0 H100", ""], duration: 1).id("box")"##)
        XCTAssertNil(try invalid.paint(2).wake)
    }

    func testPathStrokeAloneSchedulesFramesAndStops() throws {
        let stage = try Stage(##"Path("M0 0 H100").frame(width: 100, height: 40).border("#ff0000", 2).keyframes(strokeEnd: [0, 1], lineWidth: [2, 6], duration: 1, curve: "linear").id("box")"##)
        XCTAssertNotNil(try stage.paint(2).wake)
        XCTAssertEqual(try stage.paint(2.5).look.border, 4)
        let ended = try stage.paint(3.1)
        XCTAssertNil(ended.wake)
        XCTAssertEqual(ended.look.border, 2)
        XCTAssertNil(try box(".keyframes(strokeEnd: [0, 1], duration: 1)").paint(2).wake)
    }

    func testSingleColorGradientFramesWakeAndReturnToModel() throws {
        let stage = try box(##".gradient(colors: ["#ffffff"]).keyframes(gradientColors: [["#ff0000"], ["#0000ff"]], duration: 1, curve: "linear")"##)
        let first = try stage.paint(2)
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(first.look.gradientColors, [Ink(1, 0, 0), Ink(1, 0, 0)])
        let ended = try stage.paint(3.1)
        XCTAssertNil(ended.wake)
        XCTAssertNil(ended.look.gradientColors)
    }

    func testMismatchedGradientDoesNotScheduleFrames() throws {
        let stage = try box(##".gradient(colors: ["#ffffff", "#000000"]).keyframes(gradientStops: [[0], [1]], duration: 1)"##)
        XCTAssertNil(try stage.paint(2).wake)
    }

    func testOvershootDoesNotReadTheNextColorSegment() throws {
        let stage = try box(##".keyframes(background: ["#ff0000", "#00ff00", "#0000ff"], duration: 1, curve: cubicBezier(0.25, 2, 0.75, 2)).scrub(by: 0.25)"##)
        XCTAssertEqual(try stage.paint(1).look.fill.ink, Ink(0, 1, 0))
    }

    func testColorKeyframesUseSegmentTimesAndReturnToModel() throws {
        let stage = try box(##".keyframes(background: ["#000000", "#00ff00", "#0000ff"], times: [0, 0.25, 1], duration: 2, curve: "linear")"##)
        let first = try stage.paint(2)
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(first.look.fill.ink, Ink(0, 0, 0))
        XCTAssertEqual(try stage.paint(2.5).look.fill.ink, Ink(0, 1, 0))
        let middle = try XCTUnwrap(stage.paint(3.25).look.fill.ink)
        XCTAssertEqual(middle.g, 0.5, accuracy: 0.001)
        XCTAssertEqual(middle.b, 0.5, accuracy: 0.001)
        let ended = try stage.paint(4.1)
        XCTAssertNil(ended.wake)
        XCTAssertEqual(ended.look.fill.ink, Ink(1, 0, 0))
    }

    func testScrubbedForegroundResolvesCurrentPaletteAndHonorsReducedMotion() throws {
        let stage = try box(##".keyframes(color: ["text", "#0000ff"], duration: 1, curve: "linear").scrub(by: progress)"##, state: "state progress = 0")
        let day = try stage.paint(1)
        XCTAssertNil(day.wake)
        XCTAssertEqual(day.look.fill.ink, stage.painter.palette.ink(.token("text")))
        stage.painter.type.palette = try Palette(file: nil, name: "Night")
        let night = try stage.paint(2)
        XCTAssertNotEqual(day.look.fill.ink, night.look.fill.ink)
        XCTAssertEqual(night.look.fill.ink, stage.painter.palette.ink(.token("text")))
        XCTAssertEqual(try stage.paint(3, ["progress": .double(1)]).look.fill.ink, Ink(0, 0, 1))
        stage.painter.reducesMotion = true
        XCTAssertEqual(try stage.paint(4).look.fill.ink, Ink(1, 0, 0))
    }

    func testForegroundFadesWithoutDarkeningAndDividerKeepsItsOwnGeometry() throws {
        let stage = try box(##".keyframes(foreground: ["clear", "#00ff00"], duration: 1, curve: "linear").scrub(by: 0.5)"##)
        let ink = try XCTUnwrap(stage.paint(1).look.fill.ink)
        XCTAssertEqual(ink.g, 1, accuracy: 0.001)
        XCTAssertEqual(ink.a, 0.5, accuracy: 0.001)
        let divider = try Stage(##"Divider().frame(width: 100).keyframes(foreground: ["#ff0000", "#0000ff"], duration: 1, curve: "linear").scrub(by: 0.5).id("box")"##)
        let line = try divider.paint(1).look
        XCTAssertNil(line.fill.ink)
        XCTAssertEqual(line.dividerInk, Ink(0.5, 0, 0.5))
    }

    func testKeyframesShareATimelineAndReleaseTheModel() throws {
        let stage = try box(#".opacity(0.7).keyframes(opacity: [0, 1, 0], x: [0, 20, 40], y: [0, -6, 0], rotation: [0, 90, 0], scale: [1, 2, 1], times: [0, 0.25, 1], duration: 2, curve: "linear")"#)
        let first = try stage.paint(1)
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(first.look.opacity, 0)
        let middle = try stage.paint(1.5).look
        XCTAssertEqual(middle.turn.x, 20, accuracy: 0.001)
        XCTAssertEqual(middle.turn.y, -6, accuracy: 0.001)
        XCTAssertEqual(middle.turn.angle, 90, accuracy: 0.001)
        XCTAssertEqual(middle.turn.sx, 2, accuracy: 0.001)
        XCTAssertEqual(middle.turn.sy, 2, accuracy: 0.001)
        XCTAssertEqual(middle.opacity, 1, accuracy: 0.001)
        let done = try stage.paint(3)
        XCTAssertNil(done.wake)
        XCTAssertEqual(done.look.opacity, 0.7, accuracy: 0.001)
        XCTAssertEqual(done.look.turn.x, 0)
    }

    func testSizeKeyframesGrowFromTheLeadingEdgeOrAroundTheAnchor() throws {
        let edge = try box(#".keyframes(width: [0, 100], height: [40, 20], duration: 2, curve: "linear")"#)
        edge.draw(0)
        XCTAssertEqual(try edge.paint(1).look.frame, CGRect(x: 0, y: 0, width: 50, height: 30))
        XCTAssertEqual(try edge.paint(3).look.frame, CGRect(x: 0, y: 0, width: 40, height: 40))
        let anchored = try box(#".anchor("bottomTrailing").keyframes(width: [0, 100], duration: 2, curve: "linear")"#)
        anchored.draw(0)
        XCTAssertEqual(try anchored.paint(1).look.frame, CGRect(x: -10, y: 0, width: 50, height: 40))
    }

    func testKeyframesRestartAndRespectReducedMotion() throws {
        let stage = try box(#".keyframes(x: [0, 80], duration: 1, autoreverse: true, repeat: true, restart: on, curve: "linear")"#)
        stage.draw(0)
        XCTAssertEqual(try stage.paint(1.25).look.turn.x, 60, accuracy: 0.001)
        XCTAssertEqual(try stage.paint(1.5, ["on": .bool(true)]).look.turn.x, 0)
        XCTAssertEqual(try stage.paint(2).look.turn.x, 40, accuracy: 0.001)
        stage.painter.reducesMotion = true
        let still = try stage.paint(2.1)
        XCTAssertNil(still.wake)
        XCTAssertEqual(still.look.turn.x, 0)
    }

    func testScrubbedKeyframesStayStillAndFollowInput() throws {
        let stage = try box(#".keyframes(scaleX: [1, 3], scaleY: [1, 5], cornerRadius: [0, 20], duration: 2, curve: "linear").scrub(by: progress)"#, state: "state progress = 0.25")
        let first = try stage.paint(10)
        XCTAssertNil(first.wake)
        XCTAssertEqual(first.look.turn.sx, 1.5, accuracy: 0.001)
        XCTAssertEqual(first.look.turn.sy, 2, accuracy: 0.001)
        XCTAssertEqual(first.look.radii.tl, 5, accuracy: 0.001)
        let next = try stage.paint(20, ["progress": .double(0.75)])
        XCTAssertNil(next.wake)
        XCTAssertEqual(next.look.radii.tl, 15, accuracy: 0.001)
        XCTAssertNotNil(stage.painter.animated(try XCTUnwrap(stage.find("box"))))
    }

    func testKeyframesJoinGlobalAndExplicitClocks() throws {
        let global = try box(#".keyframes(x: [0, 100], duration: 2, repeat: true, phase: "global", curve: "linear")"#)
        XCTAssertEqual(try global.paint(10.5).look.turn.x, 25, accuracy: 0.001)
        let late = try box(#".keyframes(x: [0, 100], duration: 2, since: 10, delay: 0.5, curve: "linear")"#)
        XCTAssertEqual(try late.paint(11.5).look.turn.x, 50, accuracy: 0.001)
        XCTAssertNil(try late.paint(13).wake)
    }

    func testSpeedSetsTheClockOfAView() throws {
        let fast = try box(#".keyframes(x: [0, 100], duration: 2, curve: "linear").speed(2)"#)
        fast.draw(10)
        XCTAssertEqual(try fast.paint(10.5).look.turn.x, 50, accuracy: 0.001)
        XCTAssertNil(try fast.paint(11.1).wake)
        let started = try box(#".keyframes(x: [0, 100], duration: 2, since: 10, curve: "linear").speed(0.5)"#)
        XCTAssertEqual(try started.paint(11).look.turn.x, 25, accuracy: 0.001)
    }

    func testAViewWithoutSpeedStandsStillAndGoesOn() throws {
        let stage = try box(#".keyframes(x: [0, 100], duration: 2, curve: "linear").speed(on ? 0 : 1)"#)
        stage.draw(10)
        XCTAssertNotNil(try stage.paint(10.5).wake)
        for time in [10.5, 14] {
            let still = try stage.paint(time, ["on": .bool(true)])
            XCTAssertNil(still.wake)
            XCTAssertEqual(still.look.turn.x, 25, accuracy: 0.001)
            XCTAssertNotNil(stage.painter.animated(try XCTUnwrap(stage.find("box"))))
        }
        XCTAssertNotNil(try stage.paint(14, ["on": .bool(false)]).wake)
        XCTAssertEqual(try stage.paint(14.5).look.turn.x, 50, accuracy: 0.001)
    }

    func testAContainerSetsTheClockOfItsViews() throws {
        let stage = try Stage("state on = false\n" + #"ZStack(alignment: .topLeading) { Rect().frame(width: 40, height: 40).keyframes(x: [0, 100], duration: 2, curve: "linear").speed(2).id("box") }.speed(on ? 0 : 0.5).fillWidth().fillHeight()"#)
        stage.draw(10)
        XCTAssertEqual(try stage.paint(10.5).look.turn.x, 25, accuracy: 0.001)
        let still = try stage.paint(10.5, ["on": .bool(true)])
        XCTAssertNil(still.wake)
        XCTAssertEqual(try stage.paint(12).look.turn.x, 25, accuracy: 0.001)
    }

    func testTimeOffsetMovesTheClockOfAViewThatStandsStill() throws {
        let stage = try box(#".keyframes(x: [0, 100], duration: 2, curve: "linear").speed(0).timeOffset(moment)"#, state: "state moment = 0.0")
        XCTAssertEqual(try stage.paint(10).look.turn.x, 0)
        XCTAssertEqual(try stage.paint(11, ["moment": .double(1.5)]).look.turn.x, 75, accuracy: 0.001)
        XCTAssertEqual(try stage.paint(12, ["moment": .double(0.5)]).look.turn.x, 25, accuracy: 0.001)
    }

    func testBeginTimeHoldsTheAnimationsOfAView() throws {
        let stage = try box(#".keyframes(x: [0, 100], duration: 2, curve: "linear").beginTime(3)"#)
        XCTAssertNotNil(try stage.paint(10).wake)
        XCTAssertEqual(try stage.paint(12.9).look.turn.x, 0)
        XCTAssertEqual(try stage.paint(14).look.turn.x, 50, accuracy: 0.001)
        let fading = try box(#".opacity(on ? 0 : 1).animation(duration: 1, curve: "linear").speed(0)"#)
        fading.draw(0)
        fading.draw(1, ["on": .bool(true)])
        XCTAssertEqual(try fading.paint(5).look.opacity, 1)
    }

    func testAStoppedTimelineSettlesBackToTheModel() throws {
        let stage = try box(#".offset(x: 10).opacity(0.5).keyframes(x: on ? [] : [0, 100], scale: on ? [] : [1, 3], opacity: on ? [] : [1, 0], duration: 2, repeat: true, curve: "linear", settle: 0.4)"#)
        stage.draw(0)
        XCTAssertEqual(try stage.paint(1).look.turn.x, 50, accuracy: 0.001)
        let first = try stage.paint(1, ["on": .bool(true)])
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(first.look.turn.x, 50, accuracy: 0.001)
        XCTAssertEqual(first.look.turn.sx, 2, accuracy: 0.001)
        let half = try stage.paint(1.2).look
        XCTAssertEqual(half.turn.x, 30, accuracy: 0.001)
        XCTAssertEqual(half.turn.sx, 1.5, accuracy: 0.001)
        XCTAssertEqual(half.turn.sy, 1.5, accuracy: 0.001)
        XCTAssertEqual(half.opacity, 0.5, accuracy: 0.001)
        let done = try stage.paint(1.41)
        XCTAssertNil(done.wake)
        XCTAssertEqual(done.look.turn.x, 10)
        XCTAssertEqual(done.look.turn.sx, 1)
    }

    func testATimelineSnapsBackWithoutSettleWithReducedMotionAndAfterItsEnd() throws {
        let snapping = try box(#".keyframes(x: on ? [] : [0, 100], duration: 2, repeat: true, curve: "linear")"#)
        snapping.draw(0)
        snapping.draw(1)
        let snapped = try snapping.paint(1, ["on": .bool(true)])
        XCTAssertNil(snapped.wake)
        XCTAssertEqual(snapped.look.turn.x, 0)
        let source = #".keyframes(x: on ? [] : [0, 100], duration: 1, curve: "linear", settle: 1)"#
        let ended = try box(source)
        ended.draw(0)
        ended.draw(3)
        XCTAssertNil(try ended.paint(3, ["on": .bool(true)]).wake)
        let calm = try box(source)
        calm.draw(0)
        calm.draw(0.5)
        calm.painter.reducesMotion = true
        let still = try calm.paint(0.5, ["on": .bool(true)])
        XCTAssertNil(still.wake)
        XCTAssertEqual(still.look.turn.x, 0)
    }

    func testANewTimelineCoversTheOneThatSettles() throws {
        let stage = try box(#".keyframes(x: on ? [] : [0, 100], y: on ? [0, 10] : [0, 40], duration: 2, curve: "linear", settle: 1)"#)
        stage.draw(0)
        stage.draw(1)
        try stage.paint(1, ["on": .bool(true)])
        let look = try stage.paint(1.5).look
        XCTAssertEqual(look.turn.x, 25, accuracy: 0.001)
        XCTAssertEqual(look.turn.y, 2.5, accuracy: 0.001)
    }

    func testOpacityMovesBetweenBothStates() throws {
        let stage = try box(".opacity(on ? 1 : 0).animation(duration: 1, curve: \"linear\")")
        XCTAssertEqual(try stage.paint(0).look.opacity, 0)
        XCTAssertNil(try stage.paint(1).wake)
        let first = try stage.paint(2, ["on": .bool(true)])
        XCTAssertEqual(first.look.opacity, 0)
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(try stage.paint(2.25).look.opacity, 0.25, accuracy: 1e-9)
        XCTAssertEqual(try stage.paint(2.75).look.opacity, 0.75, accuracy: 1e-9)
        let last = try stage.paint(3)
        XCTAssertEqual(last.look.opacity, 1)
        XCTAssertNil(last.wake)
    }

    func testABlurMovesBetweenBothRadii() throws {
        let stage = try box(".blur(on ? 0 : 8).animation(duration: 1, curve: \"linear\")")
        XCTAssertNil(try stage.paint(0).look.blur)
        let first = try stage.paint(2, ["on": .bool(true)])
        XCTAssertEqual(first.look.blur, 8)
        XCTAssertNotNil(first.wake)
        XCTAssertEqual(try XCTUnwrap(stage.paint(2.25).look.blur), 6, accuracy: 1e-9)
        XCTAssertEqual(try XCTUnwrap(stage.paint(2.75, ["on": .bool(false)]).look.blur), 2, accuracy: 1e-9)
        XCTAssertEqual(try XCTUnwrap(stage.paint(3.25).look.blur), 5, accuracy: 1e-9)
        let last = try stage.paint(3.75)
        XCTAssertNil(last.look.blur)
        XCTAssertNil(last.wake)
    }

    func testABlurWithoutAnAnimationJumps() throws {
        let stage = try box(".blur(on ? 0 : 8)")
        try stage.paint(0)
        let changed = try stage.paint(1, ["on": .bool(true)])
        XCTAssertNil(changed.look.blur)
        XCTAssertNil(changed.wake)
    }

    func testAnInterruptedAnimationTurnsBackFromWhatItShows() throws {
        let stage = try box(".offset(x: on ? 100 : 0).animation(duration: 1, curve: \"linear\")")
        try stage.paint(0)
        try stage.paint(1, ["on": .bool(true)])
        XCTAssertEqual(try stage.paint(1.5, ["on": .bool(false)]).look.turn.x, 50, accuracy: 1e-9)
        XCTAssertEqual(try stage.paint(2).look.turn.x, 25, accuracy: 1e-9)
        XCTAssertEqual(try stage.paint(2.5).look.turn.x, 0)
    }

    func testFrameColorCornersAndTransformMoveTogether() throws {
        let stage = try Stage("""
        state on = false
        ZStack(alignment: .topLeading) {
            Rect().fill(on ? "#0000ff" : "#ff0000").frame(width: on ? 80 : 40, height: 40).cornerRadius(on ? 20 : 0)
                .scale(on ? 2 : 1).rotation(on ? 350 : 0).margin(leading: on ? 60 : 0)
                .animation(duration: 1, curve: "linear").id("box")
        }.fillWidth().fillHeight()
        """)
        try stage.paint(0)
        try stage.paint(1, ["on": .bool(true)])
        let look = try stage.paint(1.5).look
        XCTAssertEqual(look.frame, CGRect(x: 30, y: 0, width: 60, height: 40))
        XCTAssertEqual(look.radii, Radii(10))
        XCTAssertEqual(look.turn.sx, 1.5, accuracy: 1e-9)
        XCTAssertEqual(look.turn.angle, -5, accuracy: 1e-9)
        XCTAssertEqual(look.fill.ink, Ink(0.5, 0, 0.5))
    }

    func testDelayAndSpringFollowTheCurve() throws {
        let delayed = try box(".opacity(on ? 1 : 0).animation(duration: 0.5, curve: \"linear\", delay: 0.5)")
        try delayed.paint(0)
        try delayed.paint(1, ["on": .bool(true)])
        let waiting = try delayed.paint(1.5)
        XCTAssertEqual(waiting.look.opacity, 0)
        XCTAssertNotNil(waiting.wake)
        XCTAssertEqual(try delayed.paint(1.75).look.opacity, 0.5, accuracy: 1e-9)
        let spring = try box(".offset(x: on ? 100 : 0).animation(.bouncy)")
        try spring.paint(0)
        try spring.paint(1, ["on": .bool(true)])
        let highest = try (0..<120).map { try spring.paint(1 + Double($0) / 120).look.turn.x }.max()
        XCTAssertGreaterThan(try XCTUnwrap(highest), 101)
    }

    func testAChangeWithoutADurationIsImmediate() throws {
        let stage = try box(".opacity(on ? 1 : 0).animation(duration: slow ? 1 : 0, curve: \"linear\")", state: "state on = false\nstate slow = false")
        try stage.paint(0)
        let immediate = try stage.paint(1, ["on": .bool(true)])
        XCTAssertEqual(immediate.look.opacity, 1)
        XCTAssertNil(immediate.wake)
        XCTAssertEqual(try stage.paint(2, ["on": .bool(false), "slow": .bool(true)]).look.opacity, 1)
        XCTAssertEqual(try stage.paint(2.5).look.opacity, 0.5, accuracy: 1e-9)
    }

    func testAChangeWithoutADurationStopsARunningAnimation() throws {
        let stage = try box(".offset(x: x).animation(duration: slow ? 1 : 0, curve: \"linear\")", state: "state x = 0\nstate slow = true")
        try stage.paint(0)
        try stage.paint(1, ["x": .int(100)])
        let landed = try stage.paint(1.5, ["x": .int(40), "slow": .bool(false)])
        XCTAssertEqual(landed.look.turn.x, 40, accuracy: 1e-9)
        XCTAssertNil(landed.wake)
    }

    func testOnlyColorsUseTheColorAnimation() throws {
        let stage = try Stage("""
        state on = false
        ZStack(alignment: .topLeading) {
            Rect().fill(on ? "#0000ff" : "#ff0000").frame(width: 40, height: 40).opacity(on ? 1 : 0.5).colorAnimation(duration: 1, curve: "linear").id("box")
        }.fillWidth().fillHeight()
        """)
        try stage.paint(0)
        try stage.paint(1, ["on": .bool(true)])
        let look = try stage.paint(1.5).look
        XCTAssertEqual(look.opacity, 1)
        XCTAssertEqual(look.fill.ink, Ink(0.5, 0, 0.5))
    }

    func testThePaddingOfAPictureMovesWithTheAnimation() throws {
        let stage = try Stage("""
        state on = false
        ZStack(alignment: .topLeading) { Image("face").frame(width: 100, height: 60).padding(on ? 20 : 0).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight()
        """)
        var drawn = CGRect.null
        stage.painter.art = { _, canvas, rect in
            drawn = canvas.t.bounds(rect)
            return true
        }
        stage.draw(0)
        XCTAssertNotNil(stage.draw(1, ["on": .bool(true)]))
        XCTAssertEqual(drawn, CGRect(x: 0, y: 0, width: 100, height: 60))
        stage.draw(1.5)
        XCTAssertEqual(drawn, CGRect(x: 10, y: 10, width: 80, height: 40))
        XCTAssertNil(stage.draw(2))
        XCTAssertEqual(drawn, CGRect(x: 20, y: 20, width: 60, height: 20))
    }

    func testATurnedPictureDoesNotJumpWhenItsPaddingStartsToChange() throws {
        let stage = try Stage("""
        state on = false
        ZStack(alignment: .topLeading) { Image("face").frame(width: 100, height: 60).padding(leading: on ? 40 : 0).rotation(180).animation(duration: 1, curve: "linear") }.fillWidth().fillHeight()
        """)
        var drawn = CGRect.null
        stage.painter.art = { _, canvas, rect in
            drawn = canvas.place.bounds(rect)
            return true
        }
        for (time, on, left) in [(0, false, 0), (1, true, 0), (1.5, true, 20), (2, true, 40)] as [(Double, Bool, CGFloat)] {
            stage.draw(time, ["on": .bool(on)])
            XCTAssertEqual(drawn.minX, left, accuracy: 0.001, "\(time)")
            XCTAssertEqual(drawn.maxX, 100, accuracy: 0.001, "\(time)")
        }
    }

    func testAPillChangesItsCornersDuringTheWholeAnimation() throws {
        let stage = try box(".cornerRadius(on ? 8 : 999).animation(duration: 1, curve: \"linear\")")
        try stage.paint(0)
        XCTAssertEqual(try stage.paint(1, ["on": .bool(true)]).look.radii, Radii(20))
        XCTAssertEqual(try stage.paint(1.5).look.radii, Radii(14))
        XCTAssertEqual(try stage.paint(2).look.radii, Radii(8))
    }

    func testNewAndReturningViewsStartInPlace() throws {
        let stage = try box(".opacity(on ? 1 : 0.5).hidden(gone).animation(duration: 1, curve: \"linear\")", state: "state on = false\nstate gone = false")
        try stage.paint(0)
        stage.draw(1, ["gone": .bool(true)])
        XCTAssertEqual(try stage.paint(2, ["gone": .bool(false), "on": .bool(true)]).look.opacity, 1)
    }

    func testResizingTheWindowDoesNotAnimate() throws {
        let stage = try Stage("ZStack { Rect().fillWidth().fillHeight().animation(duration: 1, curve: \"linear\").id(\"box\") }.fillWidth().fillHeight()")
        try stage.paint(0)
        stage.size = CGSize(width: 300, height: 200)
        let resized = try stage.paint(1)
        XCTAssertEqual(resized.look.frame.width, 300)
        XCTAssertNil(resized.wake)
    }

    func testResizingTheWindowStopsARunningAnimation() throws {
        let stage = try Stage("""
        state part = 50
        ZStack(alignment: .leading) {
            Rect().frame(width: "\\(part)%", height: 20).animation(duration: 1, curve: "linear").id("box")
        }.fillWidth().fillHeight()
        """)
        try stage.paint(0)
        try stage.paint(1, ["part": .int(100)])
        stage.size = CGSize(width: 300, height: 200)
        let resized = try stage.paint(1.5)
        XCTAssertEqual(resized.look.frame.width, 300)
        XCTAssertNil(resized.wake)
    }

    func testAFrameThatFollowsThePointerStillFadesTheHoverColor() throws {
        let stage = try box(".offset(x: x).hoverColor(\"#0000ff\").animation(duration: 1, curve: \"linear\")", state: "state x = 0")
        try stage.paint(0)
        stage.painter.hoverColored = stage.find("box")
        stage.painter.followsPointer = true
        let moved = try stage.paint(1, ["x": .int(100)]).look
        XCTAssertEqual(moved.turn.x, 100)
        XCTAssertEqual(moved.fill.ink, Ink(1, 0, 0))
        XCTAssertEqual(try stage.paint(3).look.fill.ink, Ink(0, 0, 1))
    }

    func testAnInstanceReappearsAtItsCurrentPosition() throws {
        let stage = try Stage("""
        state x = 12
        state gone = false
        MetalView("quad", "red", instances: [["x": x, "y": 10, "width": 4, "height": 4]])
            .frame(width: 100, height: 20).animation(duration: 1, curve: "linear").hidden(gone)
        """)
        XCTAssertNil(stage.draw(0))
        stage.draw(1, ["gone": true])
        stage.draw(2, ["x": 72])
        XCTAssertNil(stage.draw(3, ["gone": false]))
        XCTAssertNotNil(stage.draw(4, ["x": 42]))
    }

    private static let turns = "state on = false\nstate gone = false\non turn() { withAnimation(1) { on = !on } }\n"

    private func requests(_ stage: Screen, _ draw: () throws -> Void) rethrows -> [String: CGSize] {
        var asked: [String: CGSize] = [:]
        stage.painter.images.host = { name, size in asked[name] = size; return HostPicture(id: 0) }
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
        for _ in 0..<2 {
            let start = stage.painter.time + 1, before = requests(stage) { stage.draw(start) }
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

    func testAMovingViewTurnsBackFromWhereItIs() throws {
        let stage = try Stage("""
        state open = false
        ZStack(alignment: .topLeading) { VStack(spacing: 0, alignment: .leading) {
            Rect().frame(width: 20, height: open ? 100 : 0)
            Rect().fill("#ff0000").frame(width: 40, height: 40).animation(duration: 1, curve: "linear").id("box")
        } }.fillWidth().fillHeight()
        """)
        for time in [0.0, 1] { XCTAssertNil(stage.draw(time)) }
        stage.draw(2, ["open": .bool(true)])
        XCTAssertEqual(try stage.paint(2.5).look.frame.minY, 50, accuracy: 0.001)
        XCTAssertNotNil(stage.draw(2.5, ["open": .bool(false)]))
        XCTAssertEqual(try stage.paint(3).look.frame.minY, 25, accuracy: 0.001)
        XCTAssertNil(try stage.paint(4).wake)
        stage.draw(5, ["open": .bool(true)])
        XCTAssertEqual(try stage.paint(5.5).look.frame.minY, 50, accuracy: 0.001)
    }

    func testAKeptLookIsTheOneOfThatFrameInEveryKindOfMotion() throws {
        for motion in [
            "",
            ".animation(duration: 0.5)",
            ".animation(.bouncy)",
            ".animation(duration: 0.4, curve: \"linear\", delay: 0.3)",
            ".colorAnimation(duration: 0.3)",
            ".animation(duration: 1.5, curve: \"linear\").colorAnimation(duration: 0.2)",
            ".keyframes(x: [0, 30, 0], opacity: [1, 0.2, 1], width: [40, 70, 40], cornerRadius: [0, 20, 0], duration: 0.7, repeat: true)",
            ".keyframes(x: low ? [] : [0, 30], scale: low ? [] : [1, 2], duration: 3, settle: 0.5)",
            ".keyframes(y: [0, 30], background: [\"#ff0000\", \"#00ff00\"], duration: 0.8, restart: low).animation(duration: 0.5)",
            ".keyframes(maskWidth: [0, 40], blur: [0, 8], shadowOpacity: [0, 1], duration: 0.6, autoreverse: true, repeat: true)",
            ".mask(path: \"M0 20 H40\", stroke: 4).keyframes(strokeEnd: [0, 1], duration: 0.5, restart: low)"
        ] {
            let source = """
            meta structuralAnimation = 0.6
            state items = [1]
            state low = false
            state mirrored = false
            \(Self.turns)
            ZStack(alignment: .topLeading) { VStack(spacing: 0, alignment: .leading) {
                for item in items key item { Rect().frame(width: 20, height: 20) }
                Rect().fill("card").hoverColor("#0000ff").pressColor("#00ff00").border("separator", low ? 3 : 1).shadow(radius: low ? 8 : 2, y: 2)
                    .frame(width: 40, height: low ? 20 : 40).cornerRadius(999).opacity(low ? 0.5 : 1).offset(x: on ? 50 : 0)\(motion).id("box")
                HStack(spacing: 0) { Rect().fill("card").fillWidth().fillHeight().cornerRadius(999).offset(x: 10).layoutDirection(.leftToRight)\(motion).id("bar") }
                    .frame(width: 60, height: low ? 10 : 30)
            } }.fillWidth().fillHeight().layoutDirection(mirrored ? .rightToLeft : .leftToRight)
            """
            let stage = try Stage(source), fresh = try Stage(source), night = try Palette(file: nil, name: "Night")
            for stage in [stage, fresh] { stage.session.engine.rightToLeft = true }
            func shown(_ stage: Stage, _ frame: Int) throws -> [String] {
                let painter = stage.painter, box = try XCTUnwrap(stage.find("box")), bar = try XCTUnwrap(stage.find("bar"))
                func forget() { if stage === fresh { painter.type.palette = painter.type.palette } }
                switch frame {
                case 5: stage.session.runtime.set("items", numbers([1, 2]))
                case 12: painter.type.palette = night
                case 18: painter.hoverColored = box
                case 24: painter.pressed = box
                case 30: (painter.pressed, painter.hoverColored) = (nil, nil)
                case 36, 80: stage.session.runtime.set("low", .bool(frame == 36))
                case 44, 90: XCTAssertTrue(stage.session.runtime.handle("turn", []))
                case 50, 135: stage.session.runtime.set("items", numbers(frame == 50 ? [2] : [2, 3]))
                case 58, 96: stage.session.runtime.set("mirrored", .bool(frame == 58))
                default: break
                }
                forget()
                let wake = stage.draw(Double(frame) / 60)
                forget()
                return ["\(painter.shown(box))", "\(painter.shown(bar))", "\(String(describing: wake))"]
            }
            for frame in 0..<150 { XCTAssertEqual(try shown(stage, frame), try shown(fresh, frame), "\(motion) \(frame)") }
        }
    }

    func testAViewThatOnlyMovesLooksTheSameWithAndWithoutARecordedStart() throws {
        let cases: [(name: String, view: String, modifiers: String)] = [
            ("plain", "Rect().fill(\"#ff0000\")", ""),
            ("theme colors", "Rect().fill(\"card\")", ".border(\"separator\", 2)"),
            ("opacity above one", "Rect().fill(\"card\")", ".opacity(1.5)"),
            ("opacity below zero", "Rect().fill(\"card\")", ".opacity(-0.5)"),
            ("negative border", "Rect().fill(\"card\")", ".border(\"#00ff00\", -2)"),
            ("round", "Rect().fill(\"card\")", ".cornerRadius(999)"),
            ("corners", "Rect().fill(\"card\")", ".cornerRadius(topLeading: 4, bottomTrailing: 30)"),
            ("turned", "Rect().fill(\"card\")", ".offset(x: 5, y: 3).scale(1.5).rotation(30)"),
            ("blur", "Rect().fill(\"card\")", ".blur(4)"),
            ("shadow", "Rect().fill(\"card\")", ".shadow(radius: 8, y: 2)"),
            ("shadow opacity above one", "Rect().fill(\"card\")", ".shadow(color: \"#000000\", radius: 8, y: 2, opacity: 1.5)"),
            ("shadow with a negative radius", "Rect().fill(\"card\")", ".shadow(color: \"#000000\", radius: -3, y: 2, opacity: 0.5)"),
            ("sides", "Rect().fill(\"card\")", ".border(\"#00ff00\", top: 2, leading: 3, bottom: 4)"),
            ("dash", "Rect().fill(\"card\")", ".border(\"#00ff00\", 2, dash: [4, 2])"),
            ("path", "Path(\"M0 0 L40 0 L40 40 Z\")", ".foreground(\"#ff0000\").stroke(end: 0.5)"),
            ("svg", ##"Svg("""<svg viewBox="0 0 24 24"><path d="M2 2 L22 22" stroke="#ff0000"/></svg>""")"##, ".stroke(end: 0.5)"),
            ("gradient", "Rect()", ".gradient(colors: [\"#ff0000\", \"#0000ff\"])"),
            ("mask", "Rect().fill(\"card\")", ".mask(path: \"M0 20 H40\", stroke: 4)"),
            ("state colors", "Rect().fill(\"card\")", ".hoverColor(\"#0000ff\").pressColor(\"#00ff00\")"),
            ("own animation", "Rect().fill(\"card\")", ".cornerRadius(999).hoverColor(\"#0000ff\").animation(duration: 0.5)"),
            ("color animation", "Rect().fill(\"card\")", ".cornerRadius(999).colorAnimation(duration: 0.3)"),
            ("keyframes", "Rect().fill(\"card\")", ".keyframes(opacity: [1, 0.2], cornerRadius: [0, 20], duration: 0.7)")
        ]
        for mirrored in [false, true] {
            for state in ["none", "hover", "press", "tracking", "resize"] {
                for (name, view, modifiers) in cases {
                    let source = Self.turns + """
                    on jump() { on = !on }
                    ZStack(alignment: .topLeading) { HStack(spacing: 0) {
                        Rect().frame(width: on ? 60 : 10, height: 10)
                        ZStack { \(view).fillWidth().fillHeight()\(modifiers).id("box") }.frame(width: on ? 90 : 40, height: on ? 60 : 40)
                    } }.fillWidth().fillHeight().layoutDirection(\(mirrored ? ".rightToLeft" : ".leftToRight"))
                    """
                    let short = try Stage(source), full = try Stage(source), rest = try Stage(source)
                    for stage in [short, full, rest] {
                        let box = try XCTUnwrap({ stage.draw(0); return stage.find("box") }(), name)
                        if state == "hover" { stage.painter.hoverColored = box }
                        if state == "press" { stage.painter.pressed = box }
                    }
                    let old = try XCTUnwrap(short.find("box")).layerFrame
                    XCTAssertTrue(rest.session.runtime.handle("jump", []))
                    let look = try rest.paint(1).look
                    for stage in [short, full] {
                        XCTAssertTrue(stage.session.runtime.handle("turn", []))
                        _ = stage.session.layout(in: stage.size)
                    }
                    let box = try XCTUnwrap(full.find("box"))
                    XCTAssertNotEqual(old.size, box.layerFrame.size, name)
                    full.painter.animations.record(box, look)
                    if state == "resize" { for stage in [short, full] { stage.size.width = 220 } }
                    let first = try [short, full].map { stage in
                        stage.painter.animations.begin(at: 1, mediaOffset: 0, size: stage.size, tracking: state == "tracking")
                        defer { stage.painter.animations.end() }
                        return "\(stage.painter.shown(try XCTUnwrap(stage.find("box"))))"
                    }
                    XCTAssertEqual(first[0], first[1], "\(name) \(state) \(mirrored)")
                    for time in [1.1, 1.5, 1.9, 2, 2.5] {
                        let looks = try [short, full].map { stage in
                            let painted = try stage.paint(time)
                            return "\(painted.look) \(String(describing: painted.wake))"
                        }
                        XCTAssertEqual(looks[0], looks[1], "\(name) \(state) \(mirrored) \(time)")
                    }
                }
            }
        }
    }

    func testKeyframesStartAnewAfterReducedMotion() throws {
        let stage = try box(#".keyframes(x: [0, 100], duration: 1, curve: "linear")"#)
        stage.draw(0)
        XCTAssertEqual(try stage.paint(0.5).look.turn.x, 50, accuracy: 0.001)
        stage.painter.reducesMotion = true
        XCTAssertNil(try stage.paint(0.6).wake)
        XCTAssertEqual(try stage.paint(0.6).look.turn.x, 0)
        stage.painter.reducesMotion = false
        XCTAssertNotNil(try stage.paint(0.7).wake)
        XCTAssertEqual(try stage.paint(1.2).look.turn.x, 50, accuracy: 0.001)
    }

    func testViewsThatStartTogetherKeepTheirOwnCurvesClocksAndStarts() throws {
        let linear = ".animation(duration: 1, curve: \"linear\")", eased = LoomCurve(kind: .timing("easeIn"), duration: 1, delay: 0).progress(at: 0.5)
        let views: [(state: String, motion: String, width: Double)] = [
            ("open", linear, 70),
            ("open", ".animation(duration: 1, curve: \"easeIn\")", 20 + 100 * eased),
            ("open", ".animation(duration: 2, curve: \"linear\")", 45),
            ("open", ".animation(duration: 1, curve: \"linear\", delay: 0.25)", 45),
            ("open", linear + ".speed(0.5)", 45),
            ("late", linear, 45)
        ]
        let marks = views.enumerated().map { "Rect().frame(width: \($1.state) ? 120 : 20, height: 20)\($1.motion).id(\"view\($0)\")" }
        let stage = try Stage("state open = false\nstate late = false\nVStack(spacing: 0, alignment: .leading) { \(marks.joined(separator: "\n")) }.fillWidth().fillHeight()")
        for time in [0.0, 1] { XCTAssertNil(stage.draw(time)) }
        stage.draw(2, ["open": .bool(true)])
        stage.draw(2.25, ["late": .bool(true)])
        stage.draw(2.5)
        for (index, view) in views.enumerated() {
            XCTAssertEqual(Double(stage.painter.shown(try XCTUnwrap(stage.find("view\(index)"))).look.frame.width), view.width, accuracy: 0.001, "\(view)")
        }
    }

    private func shot(_ modifiers: String, _ steps: [String]) throws -> Data {
        try picture("Rect().fill(on ? \"#0000ff\" : \"#ff0000\").frame(width: on ? 80 : 40, height: 40).opacity(on ? 0.5 : 1)\(modifiers)", steps)
    }

    private func picture(_ view: String, _ steps: [String]) throws -> Data {
        return try pictureData("state on = false\n\(view).onTap { on = true }", CGSize(width: 100, height: 100), steps)
    }

    func testAPictureShowsTheOldStateUntilTheAnimationStarts() throws {
        let click = ["--click", "50,50"], animation = ".animation(duration: 1, curve: \"linear\", delay: 60)"
        let old = try shot("", []), new = try shot("", click)
        XCTAssertNotEqual(old, new)
        XCTAssertEqual(try shot(animation, click), old)
        XCTAssertEqual(try shot(animation, click + ["--wait", "62"]), new)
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
