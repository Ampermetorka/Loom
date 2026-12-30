@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TransitionTests: ScreenTestCase {
    func testRowsRemovedBeforeDrawingAreReleased() throws {
        for animation in [0.0, 0.3] {
            try checkRemoval(animation: animation, drawn: false)
            try checkRemoval(animation: animation, drawn: true)
        }
    }

    private func checkRemoval(animation: Double, drawn: Bool) throws {
        let effect = animation == 0 ? fades : ""
        let runtime = try PaintStage("state items = [] ScrollView { LazyVStack { for item in items key item { Text(item)\(effect) } } }", visibleRowsOnly: true).session.runtime
        let transitions = Transitions(runtime.document, nil)
        runtime.set("items", .list([.string("row")]))
        _ = runtime.flush()
        let list = try XCTUnwrap(runtime.lazyForEaches.first)
        if drawn { transitions.begin(try XCTUnwrap(runtime.root), size: CGSize(width: 100, height: 100), scale: 1, at: 0, rests: false, blurLimit: 0, order: { $0.children }) }
        weak var row: Element?
        row = runtime.realize(list, row: 0)
        XCTAssertNotNil(row)
        transitions.flushed(runtime.flush(), animation: animation)
        runtime.set("items", .list([]))
        transitions.flushed(runtime.flush(), animation: animation)
        withExtendedLifetime((runtime, transitions)) { XCTAssertNil(row, "drawn \(drawn), animation \(animation)") }
    }

    private final class Stage: PaintStage {
        private(set) var wake: Double?

        init(_ source: String) throws {
            try super.init(source, CGSize(width: 200, height: 200), paper: Ink(1, 1, 1), follows: true)
        }

        @discardableResult
        func draw(_ time: Double, on: Bool? = nil, animated: Double = 0) -> [Drawn] {
            session.runtime.animateNextFlush(animated)
            wake = frame(time, on.map { ["on": .bool($0)] } ?? [:])
            guard let art = screen.hostedPage?.presentedArt() else { XCTFail("Missing hosted pictures"); return [] }
            return art.map {
                Drawn(name: $0.name, alpha: ($0.opacity * 1000).rounded() / 1000, rect: $0.place.bounds(CGRect(origin: .zero, size: $0.size)))
            }
        }
    }

    private func box(_ modifiers: String, on: Bool = false) throws -> Stage {
        try Stage("state on = \(on)\nZStack(alignment: .topLeading) { if on { Image(\"a\").frame(width: 40, height: 40)\(modifiers) } }.fillWidth().fillHeight()")
    }

    private let fades = ".transition(\"fade/1/linear|fade/1/linear\")"
    private let full = CGRect(x: 0, y: 0, width: 40, height: 40)

    func testAViewFadesInAndOutAndThenAsksForNoFrame() throws {
        let stage = try box(fades)
        stage.draw(0)
        XCTAssertNil(stage.wake)
        stage.draw(1, on: true)
        XCTAssertNotNil(stage.wake)
        XCTAssertEqual(stage.draw(1.5).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(2.1).map(\.alpha), [1])
        XCTAssertNil(stage.wake)
        XCTAssertEqual(stage.draw(3, on: false).map(\.alpha), [1])
        XCTAssertNotNil(stage.wake)
        XCTAssertEqual(stage.draw(3.25), [Drawn(name: "a", alpha: 0.75, rect: full)])
        XCTAssertEqual(stage.draw(4), [])
        XCTAssertNil(stage.wake)
    }

    func testGrowAndShrinkScaleAroundTheMiddle() throws {
        let stage = try box(".transition(\"grow@0.5/1/linear|shrink@0.5/1/linear\")")
        stage.draw(0)
        stage.draw(1, on: true)
        XCTAssertEqual(stage.draw(1.5), [Drawn(name: "a", alpha: 0.5, rect: CGRect(x: 5, y: 5, width: 30, height: 30))])
        XCTAssertEqual(stage.draw(2), [Drawn(name: "a", alpha: 1, rect: full)])
        stage.draw(3, on: false)
        XCTAssertEqual(stage.draw(3.5), [Drawn(name: "a", alpha: 0.5, rect: CGRect(x: 5, y: 5, width: 30, height: 30))])
        XCTAssertEqual(stage.draw(4), [])
        XCTAssertNil(stage.wake)
    }

    func testTheFirstDocumentAndAResizeShowViewsAtOnce() throws {
        let shown = try box(fades, on: true)
        XCTAssertEqual(shown.draw(0).map(\.alpha), [1])
        XCTAssertNil(shown.wake)
        let resized = try box(fades)
        resized.draw(0)
        resized.size = CGSize(width: 300, height: 200)
        XCTAssertEqual(resized.draw(1, on: true).map(\.alpha), [1])
        XCTAssertNil(resized.wake)
    }

    func testAViewRemovedWhileItEntersLeavesFromWhereItIs() throws {
        let stage = try box(fades)
        stage.draw(0)
        stage.draw(1, on: true)
        XCTAssertEqual(stage.draw(1.5, on: false).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(2).map(\.alpha), [0.25])
        XCTAssertEqual(stage.draw(2.5), [])
        XCTAssertNil(stage.wake)
    }

    func testAViewThatReturnsEntersWhileTheOldOneLeaves() throws {
        let stage = try box(fades, on: true)
        stage.draw(0)
        stage.draw(1, on: false)
        XCTAssertEqual(stage.draw(1.5, on: true).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(1.75).map(\.alpha), [0.25, 0.25])
        XCTAssertEqual(stage.draw(2.6).map(\.alpha), [1])
        XCTAssertNil(stage.wake)
    }

    func testALeavingViewKeepsItsPlaceAndOrderOutsideTheLayout() throws {
        let stage = try Stage("""
        state on = true
        ZStack(alignment: .topLeading) {
            VStack(alignment: .leading, spacing: 0) {
                Image("a").frame(width: 40, height: 40)
                if on { Image("b").frame(width: 40, height: 40).transition("|fade/1/linear") }
                Image("c").frame(width: 40, height: 40)
            }
        }.fillWidth().fillHeight()
        """)
        let before = stage.draw(0)
        stage.draw(1, on: false)
        let during = stage.draw(1.5)
        XCTAssertEqual(during.map(\.name), ["a", "b", "c"])
        let first = try XCTUnwrap(before.first), second = try XCTUnwrap(before.dropFirst().first)
        XCTAssertEqual(during.map(\.rect), [first.rect, second.rect, second.rect])
        XCTAssertEqual(stage.draw(2).map(\.name), ["a", "c"])
    }

    func testOnlyTheRootOfARemovedBranchPlaysItsExit() throws {
        let branch = """
        VStack(spacing: 0) {
            Image("a").frame(width: 40, height: 40)
            Image("b").frame(width: 40, height: 40).transition("|fade/1/linear")
        }
        """
        for (exit, names) in [(".transition(\"|fade/1/linear\")", ["a", "b"]), ("", [])] {
            let stage = try Stage("state on = true\nZStack { if on { \(branch)\(exit) } }.fillWidth().fillHeight()")
            stage.draw(0)
            stage.draw(1, on: false)
            XCTAssertEqual(stage.draw(1.5).map(\.name), names, exit)
        }
    }

    func testReduceMotionPlaysTransitionsAsTheMacDoes() throws {
        let stage = try box(fades)
        stage.set("env.reduceMotion", .bool(true))
        stage.draw(0)
        stage.draw(1, on: true)
        XCTAssertEqual(stage.draw(1.5).map(\.alpha), [0.5])
    }

    private typealias Moment = (transition: String, after: Double, alpha: Double, scale: Double, x: Double, y: Double)

    private func check(_ drawn: [Drawn], _ moment: Moment, line: UInt = #line) {
        guard drawn.count == 1, let view = drawn.first else { return XCTFail("\(moment.transition): \(drawn)", line: line) }
        let size = 40 * moment.scale, x = moment.x + 20 - size / 2, y = moment.y + 20 - size / 2
        for (shown, expected) in [(view.alpha, moment.alpha), (Double(view.rect.minX), x), (Double(view.rect.minY), y), (Double(view.rect.width), size), (Double(view.rect.height), size)] {
            XCTAssertEqual(shown, expected, accuracy: 0.002, "\(moment.transition): \(view)", line: line)
        }
    }

    func testEveryKindEntersOnItsOwnCurve() throws {
        let moments: [Moment] = [
            ("springGrow/1", 0.5, 0.5, 1.02177, 0, 0),
            ("bounce", 0.1, 0.6846, 0.1 + 0.9 * 1.061044, 0, 0),
            ("softGrow/1", 0.1, 0.6846, 0.30901, 0, 0),
            ("pop", 0.1, 0.5, 0.6 + 0.4 * 0.305946, 0, 0),
            ("pop", 0.5, 1, 1.01591, 0, 0),
            ("fade/1/spring", 0.25, 0.665, 1, 0, 0),
            ("slide", 0.125, 0.5, 1, 0, 12 * 0.315357),
            ("slideLeading", 0.1, 0.6846, 1, -40 * 0.315357, 0),
            ("slideLeft/1/linear", 0.25, 1, 1, -30, 0),
            ("slideRight/1/linear", 0.25, 1, 1, 30, 0),
            ("slideTop@100/1/spring", 0.25, 1, 1, 0, -100 * 0.334985),
            ("slideBottomFade@100/1/linear", 0.25, 0.25, 1, 0, 75),
            ("slideLeftFade/1/spring", 0.5, 0.6846, 1, -40 * 0.057962, 0),
            ("fade/1/linear+x10+y-20", 0.25, 0.25, 1, 7.5, -15),
            ("slideLeft/1/linear+x10", 0.5, 1, 1, -15, 0),
        ]
        for moment in moments {
            let stage = try box(".transition(\"\(moment.transition)|\")")
            stage.draw(0)
            stage.draw(1, on: true)
            XCTAssertNotNil(stage.wake, moment.transition)
            check(stage.draw(1 + moment.after), moment)
            XCTAssertEqual(stage.draw(2.1), [Drawn(name: "a", alpha: 1, rect: full)], moment.transition)
            XCTAssertNil(stage.wake, moment.transition)
        }
    }

    func testEveryKindLeavesOnItsOwnCurve() throws {
        let moments: [Moment] = [
            ("springShrink/1", 0.5, 0.5, 1 - 0.8 * 1.027215, 0, 0),
            ("softShrink/1", 0.1, 0.3154, 1 - 0.9 * 0.23223, 0, 0),
            ("fade/1/spring", 0.25, 0.335, 1, 0, 0),
            ("slideRight/1/linear", 0.25, 1, 1, 10, 0),
            ("slideTop@100/1/spring", 0.25, 1, 1, 0, -66.50153),
            ("slideBottomFade@100/1/linear", 0.25, 0.75, 1, 0, 25),
            ("shrink@0.5/1/linear+x20", 0.5, 0.5, 0.75, 10, 0),
        ]
        for moment in moments {
            let stage = try box(".transition(\"|\(moment.transition)\")", on: true)
            stage.draw(0)
            let image = try XCTUnwrap(stage.session.runtime.root.layoutChildren.first)
            stage.trackTransitions([image])
            XCTAssertEqual(stage.draw(1, on: false), [Drawn(name: "a", alpha: 1, rect: full)], moment.transition)
            let drawn = stage.draw(1 + moment.after)
            if moment.transition == "slideTop@100/1/spring" {
                XCTAssertEqual(drawn, [])
                check([try XCTUnwrap(stage.leavingPicture(image, name: "a"))], moment)
            } else {
                check(drawn, moment)
            }
            XCTAssertEqual(stage.draw(2), [], moment.transition)
            XCTAssertNil(stage.wake, moment.transition)
        }
    }

    func testALeadingSlideComesFromTheRightInARightToLeftView() throws {
        let stage = try box(".transition(.slideLeading)")
        stage.session.engine.rightToLeft = true
        stage.draw(0)
        stage.draw(1, on: true)
        check(stage.draw(1.1), ("slideLeading", 0.1, 0.6846, 1, 160 + 40 * 0.315357, 0))
        XCTAssertEqual(stage.draw(1.3).map(\.rect.minX), [160])
    }

    func testAViewRemovedWhileItMovesLeavesFromItsScaleAndPlace() throws {
        let stage = try box(".transition(\"grow@0.5/1/linear+x20|shrink@0.25/1/linear+y40\")")
        stage.draw(0)
        stage.draw(1, on: true)
        check(stage.draw(1.5, on: false), ("removed", 0, 0.5, 0.75, 10, 0))
        check(stage.draw(1.75), ("leaving", 0.25, 0.375, 0.625, 5, 10))
        check(stage.draw(2.25), ("leaving", 0.75, 0.125, 0.375, 0, 30))
        XCTAssertEqual(stage.draw(2.5), [])
        XCTAssertNil(stage.wake)
    }

    func testAnExitEndsBeforeTheEntranceItInterrupts() throws {
        let stage = try box(".transition(\"pop|slideRight/0.2/linear\")")
        stage.draw(0)
        stage.draw(1, on: true)
        stage.draw(1.1, on: false)
        XCTAssertEqual(stage.draw(1.2).count, 1)
        XCTAssertEqual(stage.draw(1.31), [])
        XCTAssertNil(stage.wake)
    }

    func testAViewWithOnlyOneSidePlaysTheOtherInAnAnimatedUpdate() throws {
        let stage = try box(".transition(\"|slideLeft/1/linear\")")
        stage.draw(0)
        stage.draw(1, on: true, animated: 1)
        check(stage.draw(1.5), ("enters", 0.5, 0.6846, 1, 0, 0))
        let popped = try box(".transition(.pop)", on: true)
        popped.draw(0)
        popped.draw(1, on: false, animated: 1)
        check(popped.draw(1.25), ("leaves", 0.25, 0.75, 1, 0, 0))
        XCTAssertEqual(popped.draw(2), [])
    }

    func testAViewWithoutATransitionByNameAppearsAndGoesAtOnce() throws {
        let stage = try box(".transition(\"none\")")
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: true, animated: 1), [Drawn(name: "a", alpha: 1, rect: full)])
        XCTAssertNil(stage.wake)
        XCTAssertEqual(stage.draw(2, on: false, animated: 1), [])
        XCTAssertNil(stage.wake)
    }

    func testExtremeSidesStillEnd() throws {
        for side in ["slideLeft@inf", "slideTopFade@nan", "slideRight@-5", "fade+x1e300+y-1e300", "grow@1e300", "springGrow@-1e300", "softShrink@1e300", "bounce/0", "slideLeft/-1/spring"] {
            let stage = try box(".transition(\"\(side)|\(side)\")")
            stage.draw(0)
            for step in 0..<4 { stage.draw(1 + Double(step) / 10, on: true) }
            XCTAssertEqual(stage.draw(3), [Drawn(name: "a", alpha: 1, rect: full)], side)
            XCTAssertNil(stage.wake, side)
            for step in 0..<4 { stage.draw(4 + Double(step) / 10, on: false) }
            XCTAssertEqual(stage.draw(6), [], side)
            XCTAssertNil(stage.wake, side)
        }
    }

    func testAFadeWithoutSidesLeavesOnlyWithAnAnimatedUpdate() throws {
        let stage = try box(".transition(\"fade\")")
        stage.draw(0)
        stage.draw(1, on: true)
        XCTAssertEqual(stage.draw(1.1).map(\.alpha), [0.5])
        stage.draw(2)
        XCTAssertEqual(stage.draw(3, on: false), [])
        stage.draw(4, on: true)
        stage.draw(5)
        XCTAssertEqual(stage.draw(6, on: false, animated: 1).map(\.alpha), [1])
        XCTAssertEqual(stage.draw(6.5).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(7), [])
    }

    func testAFadeWithItsOwnAnimationLeavesWithoutAnAnimatedUpdate() throws {
        let stage = try box(".transition(\"fade\").animation(duration: 1, curve: \"linear\")")
        stage.draw(0)
        stage.draw(1, on: true)
        XCTAssertEqual(stage.draw(1.5).map(\.alpha), [0.5])
        stage.draw(3)
        XCTAssertEqual(stage.draw(4, on: false).map(\.alpha), [1])
        XCTAssertEqual(stage.draw(4.5).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(5), [])
    }

    func testAContentTransitionContainerTakesNoExit() throws {
        let stage = try Stage("state on = true\nZStack { if on { Image(\"a\").frame(width: 40, height: 40).transition(\"|fade/1/linear\") } }.contentTransition(\"fade\").fillWidth().fillHeight()")
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: false), [])
        XCTAssertEqual(stage.screen.hostedPage?.hasLeavingViews, false)
        XCTAssertEqual(try XCTUnwrap(stage.wake), 1.0 / 60, accuracy: 1e-9)
        XCTAssertEqual(stage.draw(1.17), [])
        XCTAssertEqual(try XCTUnwrap(stage.wake), 1.0 / 60, accuracy: 1e-9)
        XCTAssertEqual(stage.draw(1.18.nextUp), [])
        XCTAssertNil(stage.wake)
    }

    private let column = """
    state on = true
    state level = 0
    VStack(alignment: .leading, spacing: 0) {
        Image("a").frame(width: 40, height: 40).zIndex(level)
        if on { Image("b").frame(width: 40, height: 40).transition("|fade/1/linear") }
        Image("c").frame(width: 40, height: 40)
    }.fillWidth().fillHeight()
    """

    func testALeavingViewKeepsItsOrderAmongRaisedSiblings() throws {
        let stage = try Stage(column.replacingOccurrences(of: "level = 0", with: "level = 2"))
        XCTAssertEqual(stage.draw(0).map(\.name), ["b", "c", "a"])
        stage.draw(1, on: false)
        XCTAssertEqual(stage.draw(1.5).map(\.name), ["b", "c", "a"])
    }

    func testNothingIsArrangedWhileNothingLeaves() throws {
        let stage = try Stage(column)
        stage.draw(0)
        XCTAssertEqual(stage.screen.hostedPage?.hasTransitions, false)
        XCTAssertEqual(stage.leavingCount, 0)
        stage.draw(1, on: false)
        XCTAssertEqual(stage.screen.hostedPage?.hasTransitions, true)
        XCTAssertEqual(stage.leavingCount, 1)
        stage.draw(3)
        XCTAssertEqual(stage.screen.hostedPage?.hasTransitions, false)
        XCTAssertEqual(stage.leavingCount, 0)
    }

    func testAnUpdateWithStructuralAnimationFadesAViewOut() throws {
        let stage = try box(".transition(\"fade\")", on: true)
        stage.session.structuralAnimation = 1
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: false).map(\.alpha), [1])
        XCTAssertEqual(stage.draw(1.5).map(\.alpha), [0.5])
        XCTAssertEqual(stage.draw(2), [])
    }

    func testAnAnimatedUpdateFadesAPlainViewInAndOut() throws {
        let stage = try box("")
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: true, animated: 1), [])
        XCTAssertNotNil(stage.wake)
        check(stage.draw(1.5), ("enters", 0.5, 0.6846, 1, 0, 0))
        XCTAssertEqual(stage.draw(2.1), [Drawn(name: "a", alpha: 1, rect: full)])
        XCTAssertNil(stage.wake)
        XCTAssertEqual(stage.draw(3, on: false, animated: 1), [Drawn(name: "a", alpha: 1, rect: full)])
        XCTAssertNotNil(stage.wake)
        check(stage.draw(3.25), ("leaves", 0.25, 0.75, 1, 0, 0))
        XCTAssertEqual(stage.draw(4), [])
        XCTAssertNil(stage.wake)
    }

    func testAPlainViewComesAndGoesAtOnceInAnUpdateThatDoesNotAnimate() throws {
        let stage = try box("")
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: true), [Drawn(name: "a", alpha: 1, rect: full)])
        XCTAssertNil(stage.wake)
        XCTAssertEqual(stage.draw(2, on: false), [])
        XCTAssertNil(stage.wake)
    }

    func testAPlainViewComesAndGoesAtOnceInAResizeAndInAQuietUpdate() throws {
        for isQuiet in [false, true] {
            let stage = try box("")
            stage.draw(0)
            for (time, on) in [(1.0, true), (2.0, false)] {
                if isQuiet { stage.screen.skipNextAppearances() } else { stage.size.width += 100 }
                XCTAssertEqual(stage.draw(time, on: on, animated: 1).map(\.alpha), on ? [1] : [])
                XCTAssertNil(stage.wake)
            }
        }
    }

    func testAPlainViewTakesTheDurationOfTheScreenOrOfTheApp() throws {
        for asksForOne in [false, true] {
            let stage = try box("")
            stage.draw(0)
            if asksForOne {
                let curve = LoomCurve(kind: .timing("easeOut"), duration: 0.2, delay: 0)
                stage.session.runtime.animateNextFlush(curve.duration, curve: curve)
            } else {
                stage.session.structuralAnimation = 0.2
            }
            stage.draw(1, on: true)
            check(stage.draw(1.1), ("enters", 0.1, 0.6846, 1, 0, 0))
            XCTAssertEqual(stage.draw(1.3), [Drawn(name: "a", alpha: 1, rect: full)])
            XCTAssertNil(stage.wake)
        }
    }

    func testNoneOnAParentWithoutALayerStopsTheFadeOfItsNewViews() throws {
        for (parent, alpha) in [("VStack { VIEW }", 1), ("VStack { ZStack { VIEW } }", 1), ("VStack { ZStack { VIEW }.background(\"#ff0000\") }", 0.685)] {
            let view = "if on { Image(\"a\").frame(width: 40, height: 40) }"
            let stage = try Stage("state on = false\n\(parent.replacingOccurrences(of: "VIEW", with: view)).transition(\"none\")")
            stage.draw(0)
            stage.draw(1, on: true, animated: 1)
            XCTAssertEqual(stage.draw(1.5).map(\.alpha), [alpha], parent)
            stage.draw(3, on: false, animated: 1)
            XCTAssertEqual(stage.draw(3.5).map(\.alpha), [0.5], parent)
        }
    }

    func testANewBranchFadesEachViewWithALayerAndLeavesAsOne() throws {
        for (background, card) in [("", nil), (".background(\"#ff0000\")", 0.685)] as [(String, Double?)] {
            let stage = try Stage("""
            state on = false
            ZStack {
                if on {
                    VStack(spacing: 0) {
                        Image("a").frame(width: 40, height: 40)
                        Image("b").frame(width: 40, height: 40).transition("fade/1/linear")
                    }\(background)
                }
            }.fillWidth().fillHeight()
            """)
            stage.draw(0)
            stage.draw(1, on: true, animated: 1)
            let branch = try XCTUnwrap(stage.session.runtime.root.layoutChildren.first), views = [branch] + branch.children
            stage.trackTransitions(views)
            func opacities(_ time: Double, _ names: [String]) -> [Double?] {
                XCTAssertEqual(stage.draw(time).map(\.name).reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }, names, background)
                return views.map { stage.transition($0).map { ($0.opacity * 1000).rounded() / 1000 } }
            }
            XCTAssertEqual(opacities(1.5, ["a", "b"]), [card, 0.685, 0.5], background)
            XCTAssertEqual(opacities(2.1, ["a", "b"]), [nil, nil, nil], background)
            stage.draw(3, on: false, animated: 1)
            XCTAssertEqual(opacities(3.5, ["a", "b"]), [0.5, nil, nil], background)
            XCTAssertEqual(opacities(4, []), [nil, nil, nil], background)
        }
    }

    func testRowsThatComeAndGoFadeInTheirPlaces() throws {
        for (level, before, during) in [(0, ["a", "b", "c", "d", "f"], ["a", "e", "b", "c", "d", "f"]), (2, ["b", "c", "d", "f", "a"], ["e", "b", "c", "d", "f", "a"])] {
            let stage = try Stage("""
            state rows = ["a", "b", "c", "d"]
            VStack(alignment: .leading, spacing: 0) {
                for row in rows key row { Image(row).frame(width: 40, height: 40).zIndex(row == "a" ? \(level) : 0) }
                Image("f").frame(width: 40, height: 40)
            }.fillWidth().fillHeight()
            """)
            let old = stage.draw(0)
            XCTAssertEqual(old.map(\.name), before)
            stage.session.runtime.animateNextFlush(1)
            stage.session.runtime.set("rows", .list(["a", "e", "d"].map { .string($0) }))
            stage.draw(1)
            let drawn = stage.draw(1.5), alphas = ["b": 0.5, "c": 0.5, "e": 0.685]
            XCTAssertEqual(drawn.map(\.name), during)
            XCTAssertEqual(drawn.map(\.alpha), during.map { alphas[$0] ?? 1 })
            for name in ["b", "c"] { XCTAssertEqual(drawn.first { $0.name == name }?.rect, old.first { $0.name == name }?.rect) }
            XCTAssertEqual(stage.draw(2.1).map(\.name), during.filter { $0 != "b" && $0 != "c" })
        }
    }

    func testViewsAtTheTopOfADocumentFadeOutInTheirPlaces() throws {
        for (modifiers, rows) in [("", false), (fades, false), ("", true), (fades, true)] {
            let stage = try Stage(rows ? """
            state on = true
            for row in on ? ["a", "b"] : ["b"] key row { Image(row).frame(width: row == "a" ? 40 : 60, height: 40)\(modifiers) }
            """ : "state on = true\nif on { Image(\"a\").frame(width: 40, height: 40)\(modifiers) }")
            let old = stage.draw(0)
            XCTAssertEqual(old.map(\.name), rows ? ["a", "b"] : ["a"])
            stage.draw(1, on: false, animated: 1)
            XCTAssertEqual(stage.draw(1.5), old.map { Drawn(name: $0.name, alpha: $0.name == "a" ? 0.5 : 1, rect: $0.rect) })
            XCTAssertEqual(stage.draw(2.1), old.filter { $0.name == "b" })
            XCTAssertNil(stage.wake)
        }
    }

    func testAShownViewWhoseFlagsWereClearedDoesNotEnterAgain() throws {
        for modifiers in ["", fades] {
            let stage = try Stage("state on = false\nZStack(alignment: .topLeading) { Image(\"a\").frame(width: 40, height: 40).cornerRadius(on ? 4 : 0)\(modifiers) }.fillWidth().fillHeight()")
            XCTAssertEqual(stage.draw(0), [Drawn(name: "a", alpha: 1, rect: full)])
            try XCTUnwrap(stage.session.runtime.root.children.first).dirty = []
            XCTAssertEqual(stage.draw(1, on: true, animated: 1), [Drawn(name: "a", alpha: 1, rect: full)])
            XCTAssertEqual(stage.screen.hostedPage?.hasTransitions, false)
        }
    }

    func testTwoUpdatesBeforeAFrameFadeOutOnlyWhatWasDrawn() throws {
        let stage = try Stage("""
        state rows = ["a", "b", "c"]
        VStack(spacing: 0) { for row in rows key row { Image(row).frame(width: 40, height: 40) } }
        """)
        stage.draw(0)
        for names in [["a", "d", "c"], ["c"]] {
            stage.session.runtime.animateNextFlush(1)
            stage.session.runtime.set("rows", .list(names.map { .string($0) }))
            _ = stage.session.layout(in: stage.size)
        }
        stage.draw(1)
        let drawn = stage.draw(1.5)
        XCTAssertEqual(drawn.map(\.name), ["a", "b", "c"])
        XCTAssertEqual(drawn.map(\.alpha), [0.5, 0.5, 1])
    }

    func testAQuietUpdateShowsRowsAtOnce() throws {
        let stage = try Stage(#"state rows = [0,1,2,3,4,5,6,7,8,9]"# + "\n" + #"ScrollView { List(spacing: 0) { for row in rows key row { Image("\(row)").frame(width: 40, height: 40) } } }.fillWidth().fillHeight()"#)
        stage.draw(0)
        stage.session.runtime.animateNextFlush(1)
        stage.session.runtime.set("rows", .list(([0, 99] + Array(2..<10)).map(Value.int)))
        stage.screen.skipNextAppearances()
        XCTAssertEqual(stage.draw(1).filter { $0.name == "1" || $0.alpha != 1 }, [])
        XCTAssertEqual(stage.screen.hostedPage?.hasTransitions, false)
    }

    func testOnlyTheShownAlternativeFadesOut() throws {
        for (width, other, before, during) in [(100, 60, ["a"], ["a", "b"]), (400, 60, ["c"], ["c", "b"]), (400, 300, ["b"], ["b"])] {
            let stage = try Stage("""
            state on = true
            ZStack(alignment: .topLeading) {
                ViewThatFits {
                    if on { Image("a").frame(width: \(width), height: 40) }
                    if on { Image("c").frame(width: \(other), height: 40) }
                    Image("b").frame(width: 40, height: 40)
                }
            }.fillWidth().fillHeight()
            """)
            XCTAssertEqual(stage.draw(0).map(\.name), before)
            stage.draw(1, on: false, animated: 1)
            XCTAssertEqual(stage.draw(1.5).map(\.name), during)
        }
    }

    func testAHiddenViewAsksForNoFrame() throws {
        for view in ["Image(\"a\").hidden(true)", "VStack { Image(\"a\") }.hidden(true)"] {
            let stage = try Stage("state on = false\nZStack { if on { \(view) } }.fillWidth().fillHeight()")
            stage.draw(0)
            for (time, on) in [(1.0, true), (2.0, false)] {
                XCTAssertEqual(stage.draw(time, on: on, animated: 1), [], view)
                XCTAssertNil(stage.wake, view)
            }
        }
    }

    func testAFixtureShowsItsLastStateAtOnce() throws {
        let stage = try box(fades)
        stage.painter.isFixture = true
        stage.draw(0)
        XCTAssertEqual(stage.draw(1, on: true).map(\.alpha), [1])
        XCTAssertEqual(stage.draw(2, on: false), [])
        XCTAssertNil(stage.wake)
    }

}
