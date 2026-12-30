#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableScrollFlightTests: HeldMotionTestCase {
    private let height: CGFloat = 200
    private var answers: [Bool] = []

    override func setUp() {
        super.setUp()
        let still = LoomPortableInput.shared.reducesMotion
        answers = []
        addTeardownBlock { LoomPortableInput.shared.reducesMotion = still }
    }

    private func open(_ count: Int = 5000, at offset: CGFloat = 0, row: String = "Rect().fillWidth().frame(height: 20)", scroller: String = "ScrollView") throws -> (view: LoomView, list: Element) {
        let source = """
        state rows = []
        state tall = -1
        \(scroller) { List(spacing: 0) { for row in rows key row { \(row).id("row" + str(row)) } } }.fillWidth().fillHeight().id("list")
        """
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), initialState: ["rows": numbers(Array(0..<count))],
                            frame: CGRect(x: 0, y: 0, width: 100, height: height), trust: .app)
        let list = try XCTUnwrap(view.firstScroll())
        view.scroll(list, toOffset: offset, animated: false)
        drawFrame(view)
        return (view, list)
    }

    private func fly(_ page: (view: LoomView, list: Element), to offset: CGFloat, duration: Double = 1) {
        page.view.scroll(page.list, toOffset: offset, animated: true, duration: duration, timing: .named("linear")) { self.answers.append($0) }
    }

    func testAFlightToTheEndFollowsTheEnd() throws {
        for scroller in ["ScrollView", "ScrollView(anchor: .bottom)"] {
            let page = try open(at: 0, scroller: scroller)
            answers = []
            XCTAssertEqual(page.list.anchorsBottom, scroller.contains("bottom"))
            fly(page, to: page.list.maxScrollOffset)
            drawFrame(page.view, after: 0.5)
            page.view.runtime.set("rows", numbers(Array(0..<5005)))
            page.view.updateNow()
            XCTAssertEqual(answers, [], scroller)
            drawFrame(page.view)
            let shown = page.list.scrollOffset.y
            XCTAssertLessThan(shown, page.list.maxScrollOffset - 100, scroller)
            drawFrame(page.view, after: 0.25)
            XCTAssertGreaterThan(page.list.scrollOffset.y, shown, scroller)
            drawFrame(page.view, after: 0.25)
            XCTAssertEqual(page.list.maxScrollOffset, 99_900, scroller)
            XCTAssertEqual(page.list.scrollOffset.y, 99_900, scroller)
            XCTAssertEqual(page.list.sticksToBottom, page.list.anchorsBottom, scroller)
            XCTAssertEqual(answers, [true], scroller)
        }
    }

    func testAScrollInsideAPresentationUpdateDoesNotLayOut() throws {
        let page = try open(at: 1000)
        let laidOut = page.view.surface.session.lastUpdate
        page.view.performPresentationUpdate { fly(page, to: 0) }
        XCTAssertEqual(page.view.surface.session.lastUpdate, laidOut)
        drawFrame(page.view, after: 1)
        XCTAssertEqual(page.list.scrollOffset.y, 0)
    }

    func testTheUserStopsAFarFlightWhereItIsShown() throws {
        for stop in [{ view, list in view.scrollByUser(list, by: 0) }, { _, list in list.scrollOffset.y -= 7 }] as [(LoomView, Element) -> Void] {
            let page = try open(at: 90_000)
            answers = []
            fly(page, to: 0)
            drawFrame(page.view, after: 0.5)
            XCTAssertEqual(page.list.scrollOffset.y, 100, accuracy: 0.5)
            stop(page.view, page.list)
            let stopped = page.list.scrollOffset.y
            for _ in 0..<4 { drawFrame(page.view, after: 0.3) }
            XCTAssertEqual(page.list.scrollOffset.y, stopped)
            XCTAssertEqual(answers, [false])
        }
    }

    func testASecondScrollStartsFromTheShownOffsetAndEachAnswersOnce() throws {
        let page = try open(at: 1000)
        fly(page, to: 1200)
        drawFrame(page.view, after: 0.5)
        page.view.scroll(page.list, toOffset: 1000, animated: true, duration: 1, timing: .named("linear")) { self.answers.append($0) }
        XCTAssertEqual(answers, [false])
        XCTAssertEqual(page.list.scrollOffset.y, 1100, accuracy: 0.5)
        drawFrame(page.view, after: 0.5)
        XCTAssertEqual(page.list.scrollOffset.y, 1050, accuracy: 0.5)
        drawFrame(page.view, after: 0.6)
        drawFrame(page.view, after: 0.6)
        XCTAssertEqual(page.list.scrollOffset.y, 1000)
        XCTAssertEqual(answers, [false, true])
    }

    func testRemovingTheRequestedRowEndsItsJump() throws {
        let page = try open(100)
        page.view.scroll(page.list, toOffset: 0, position: .init(key: .int(60), offset: 20), animated: true, duration: 1, timing: .named("linear")) { self.answers.append($0) }
        XCTAssertEqual(page.view.restingScrollOffset(of: page.list), 1180)
        drawFrame(page.view, after: 0.25)
        XCTAssertTrue(answers.isEmpty)
        page.view.runtime.set("rows", numbers(Array(0..<100).filter { $0 != 60 }))
        page.view.updateNow()
        XCTAssertNil(page.view.scrollFlight(of: page.list))
        XCTAssertEqual(answers, [false])
        drawFrame(page.view, after: 2)
        XCTAssertEqual(answers, [false])
        page.view.runtime.set("rows", numbers([1, 2, 3]))
        page.view.updateNow()
        fly(page, to: 5000)
        XCTAssertEqual(answers, [false, true])
        XCTAssertNil(page.view.scrollFlight(of: page.list))
    }

    private func checkUserScroll(_ view: LoomView, _ list: Element, line: UInt = #line) {
        XCTAssertTrue(view.runtime.ownsScroll(list), line: line)
        let before = list.scrollPosition
        view.scrollByUser(list, by: 27)
        XCTAssertEqual(list.scrollPosition, before + 27, line: line)
    }

    func testAHostedChildCanStillScrollItsList() throws {
        let parent = try open(100), child = try open(200)
        parent.view.addSubview(child.view)
        child.view.updateNow()
        checkUserScroll(child.view, child.list)
        XCTAssertEqual(parent.list.scrollPosition, 0)
    }

    func testAPinnedRowsListStillAcceptsUserScroll() throws {
        let source = try open(200)
        let overlay = try LoomCompiler.compile("""
        ZStack { ScrollView { Rect().frame(height: 4000) }.frame(width: 100, height: 80).rowPin(id: "pin", from: 0, to: 10, line: 0).id("inner") }
        """)
        let pins = LoomView(document: overlay, context: LoomUIContext(theme: .light, localize: { $0 }), initialState: [:], frame: source.view.bounds, trust: .app)
        source.view.addSubview(pins)
        pins.pinRows(to: source.view)
        pins.updateNow()
        checkUserScroll(pins, try XCTUnwrap(pins.scrollElement(id: "inner")))
        checkUserScroll(source.view, source.list)
    }

    func testReloadingTheSameDocumentKeepsTheListScrollable() throws {
        let (view, list) = try open(200)
        view.reload(context: LoomUIContext(theme: .light, localize: { $0 }), document: view.runtime.document)
        view.updateNow()
        XCTAssertTrue(view.firstScroll() === list)
        checkUserScroll(view, list)
    }

    func testInputForARetiredListCannotCancelTheNextPagesJump() throws {
        let (view, retired) = try open(200)
        let next = try LoomCompiler.compile("ScrollView { Rect().frame(height: 4000) }.fillWidth().fillHeight()")
        view.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: next)
        drawFrame(view)
        let current = try XCTUnwrap(view.firstScroll())
        XCTAssertFalse(current === retired)
        XCTAssertFalse(view.runtime.ownsScroll(retired))
        XCTAssertEqual(current.scrollInstance, retired.scrollInstance)
        fly((view, current), to: 200)
        drawFrame(view, after: 0.5)
        XCTAssertEqual(current.scrollPosition, 100, accuracy: 0.01)
        view.scrollByUser(retired, by: -7)
        XCTAssertTrue(answers.isEmpty)
        drawFrame(view, after: 0.5)
        XCTAssertEqual(current.scrollPosition, 200, accuracy: 0.01)
        XCTAssertEqual(answers, [true])
    }

    func testReplacingThePageInAReplyKeepsEachBinderOnItsOwnDocument() throws {
        let (view, list) = try open(200)
        let middle = try LoomCompiler.compile("Spacer()"), last = try LoomCompiler.compile(#"ScrollView { Rect().frame(height: 3000) }.fillWidth().fillHeight().id("third")"#)
        var bound: [Document] = []
        view.scroll(list, toOffset: 200, animated: true, duration: 1) { landed in
            self.answers.append(landed)
            XCTAssertEqual(bound, [middle])
            XCTAssertTrue(view.theme.isDark)
            view.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: last) { current in
                XCTAssertEqual(current.runtime.document, last)
                bound.append(current.runtime.document)
            }
        }
        view.update(context: LoomUIContext(theme: .dark, localize: { $0 }), document: middle) { current in
            XCTAssertEqual(current.runtime.document, middle)
            bound.append(current.runtime.document)
        }
        drawFrame(view, after: 2)
        XCTAssertEqual(bound, [middle, last])
        XCTAssertEqual(view.runtime.document, last)
        XCTAssertEqual(try XCTUnwrap(view.scrollElement(id: "third")).maxScrollOffset, 2800)
        XCTAssertFalse(view.theme.isDark)
        XCTAssertEqual(answers, [false])
    }

    func testAClosingReplyMovesOnlyTheReplacementList() throws {
        let (view, old) = try open(200)
        let next = try LoomCompiler.compile("ScrollView { Rect().frame(height: 4000) }.fillWidth().fillHeight()")
        view.scroll(old, toOffset: 200, animated: true, duration: 1, timing: .named("linear")) { landed in
            self.answers.append(landed)
            guard let list = view.firstScroll() else { return XCTFail("Missing replacement list") }
            self.fly((view, list), to: 150)
        }
        drawFrame(view, after: 0.5)
        view.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: next)
        XCTAssertEqual(answers, [false])
        drawFrame(view, after: 1)
        XCTAssertEqual(try XCTUnwrap(view.firstScroll()).scrollPosition, 150)
        XCTAssertEqual(old.scrollPosition, 100, accuracy: 0.01)
        XCTAssertEqual(answers, [false, true])
    }

    func testClosingAPageDuringAJumpLeavesNoLateCallback() throws {
        let page = try open(at: 1000), later = LoomHostMotion.later
        var alarms: [() -> Void] = []
        LoomHostMotion.later = { alarms.append($1) }
        defer { LoomHostMotion.later = later }
        fly(page, to: 1200)
        drawFrame(page.view, after: 0.5)
        XCTAssertEqual(page.list.scrollPosition, 1100, accuracy: 0.01)
        XCTAssertEqual(alarms.count, 1)
        page.view.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: try LoomCompiler.compile("Text(\"closed\")"))
        XCTAssertEqual(answers, [false])
        now += 1
        for alarm in alarms { alarm() }
        drawFrame(page.view)
        XCTAssertEqual(page.list.scrollPosition, 1100, accuracy: 0.01)
        XCTAssertEqual(answers, [false])
        XCTAssertNil(page.view.scrollFlight(of: page.list))
    }

    func testReducedMotionJumps() throws {
        let page = try open(at: 1000)
        LoomPortableInput.shared.reducesMotion = true
        fly(page, to: 50)
        XCTAssertEqual(page.list.scrollOffset.y, 50)
        XCTAssertEqual(answers, [true])
    }

    func testAFlightNobodyDrawsStillAnswers() throws {
        let page = try open(at: 1000), later = LoomHostMotion.later
        var alarms: [(delay: Double, ring: () -> Void)] = []
        LoomHostMotion.later = { alarms.append(($0, $1)) }
        defer { LoomHostMotion.later = later }
        fly(page, to: 0)
        XCTAssertEqual(alarms.count, 1)
        now += 0.4
        alarms.removeFirst().ring()
        XCTAssertEqual(answers, [])
        XCTAssertEqual(try XCTUnwrap(alarms.first).delay, 0.65, accuracy: 0.001)
        now += try XCTUnwrap(alarms.first).delay
        alarms.removeFirst().ring()
        XCTAssertEqual(page.list.scrollOffset.y, 0)
        XCTAssertEqual(answers, [true])
        XCTAssertTrue(alarms.isEmpty)
    }
}
#endif
