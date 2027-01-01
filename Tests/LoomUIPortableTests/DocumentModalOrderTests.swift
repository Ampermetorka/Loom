#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class DocumentModalOrderTests: HeldMotionTestCase {
    private typealias Modal = LoomDocumentModal

    static let chrome = """
    state modal = nil
    state footer = nil
    state requested = nil
    state bw = 0
    state bh = 0
    state line = 0
    state done = "chrome"
    state moveBox = true
    state turn = 0
    state moves = nil
    on present(steps, layer) {
        emit("present")
        moves = ["done": done]
        turn = turn + 1
    }
    on dismiss(kind, layer) {
        emit("dismiss")
        moves = ["done": done]
        turn = turn + 1
    }
    ZStack {
        ZStack(alignment: .topLeading) {
            Spacer().frame(width: requested[0], height: requested[1]).id("modal.page")
            Media("modal:content").frame(width: requested[0], height: requested[1]).id("modal.content")
        }.border("#00000080", width: line).id("modal.container")
        if moveBox {
            Spacer().frame(width: 0, height: 0).keyframes(opacity: moves == nil ? [] : [1, 0], duration: 0.8, curve: "linear", restart: turn).id("modal.motion.box")
        }
        Spacer().frame(width: 0, height: 0).keyframes(opacity: moves == nil ? [] : [1, 0], duration: 0.2, curve: "linear", restart: turn).id("modal.motion.chrome")
    }.frame(width: bw, height: bh)
    """

    private let window = LoomViewWindow(size: CGSize(width: 800, height: 600))
    private var page: TestModalContent!
    private var keys = LoomDocumentModal.Bindings()
    private var reacts: [String: () -> Void] = [:]
    private var observer: NSObjectProtocol?

    override func setUpWithError() throws {
        page = TestModalContent(try LoomCompiler.compile(Self.chrome))
        window.onFocusChange = { [unowned self] in note($0 == nil ? "focus nothing" : "focus page") }
        observer = NotificationCenter.default.addObserver(forName: Modal.stackDidChange, object: nil, queue: nil) { [unowned self] _ in
            note("stack \(Modal.presented.count)")
        }
        Modal.host.bind = { [unowned self] _, _, keys, _ in
            self.keys = keys
            note(keys.closingPress == nil ? "bind" : "bind closing")
        }
        Modal.host.unbind = { [unowned self] _, _ in note("unbind") }
        Modal.host.prepare = { [unowned self] _, attach in
            attach()
            note("place")
            return { [unowned self] in note("reveal") }
        }
    }

    override func tearDown() {
        reacts = [:]
        observer.map(NotificationCenter.default.removeObserver)
        window.onFocusChange = nil
        Modal.host = .init()
        for modal in Modal.presented { modal.dismiss(.noneDelayed(duration: 0)) }
        super.tearDown()
    }

    private func note(_ event: String) { page.events.append(event) }

    private func taken() -> [String] {
        defer { page.events = [] }
        return page.events
    }

    private func modal(animated: Bool = true, isOverlay: Bool = false, source: LoomHostView? = nil, change: (inout LoomDocumentModal.Traits) -> Void = { _ in }) -> LoomDocumentModal {
        page = TestModalContent(page.chrome, border: page.border)
        page.heard = { [unowned self] in reacts[$0]?() }
        page.whenReady = { [unowned self] ready in
            ready()
            return { [unowned self] in note("stop") }
        }
        change(&page.modalTraits)
        let modal = LoomDocumentModal(content: page, window: window, animated: animated, isOverlay: isOverlay, morphSource: source.map { view in { view } })
        modal.rootView.onEvent = { [unowned self] event, _ in note(event) }
        return modal
    }

    func testAModalOpensAndClosesInOrder() {
        let modal = modal()
        XCTAssertEqual(taken(), ["attach", "bind", "stack 1"])
        modal.show()
        XCTAssertEqual(taken(), ["willAppear", "place", "focus page", "reveal", "present"])
        pass(0)
        pass(0.1)
        XCTAssertEqual(taken(), [])
        pass(0.2)
        XCTAssertEqual(taken(), ["didAppear"])
        modal.dismiss { [unowned self] in note("before") }
        XCTAssertEqual(taken(), ["stop", "unbind", "bind closing", "willDisappear", "stack 0", "before", "dismiss"])
        pass(0)
        pass(0.3)
        XCTAssertEqual(taken(), ["focus nothing", "unbind", "didDisappear", "detach"])
        XCTAssertNil(modal.rootView.superview)

        let still = self.modal(animated: false) { $0.focus = false }
        window.makeFirstResponder(page.view)
        _ = taken()
        still.show()
        XCTAssertEqual(taken(), ["willAppear", "place", "focus nothing", "didAppear", "reveal"])
    }

    func testAPageThatIsReadyAgainOrShownAgainIsPresentedOnce() {
        let modal = modal(animated: false)
        var ready: () -> Void = {}
        page.whenReady = { [unowned self] in
            ready = $0
            note("asks")
            return {}
        }
        _ = taken()
        modal.show()
        modal.show()
        XCTAssertEqual(taken(), ["asks"])
        reacts["willAppear"] = { ready() }
        ready()
        ready()
        modal.show()
        XCTAssertEqual(taken(), ["willAppear", "place", "focus page", "didAppear", "reveal"])
    }

    func testAModalClosedBeforeShowNeverSubscribes() {
        let modal = modal()
        var subscriptions = 0
        page.whenReady = { _ in
            subscriptions += 1
            return {}
        }
        modal.dismiss(.noneDelayed(duration: 0))
        modal.show()
        XCTAssertEqual(subscriptions, 0)
        XCTAssertNil(modal.rootView.superview)
    }

    func testAModalClosedBeforeItIsReadyIsNeverPresented() {
        let modal = modal()
        var notify: (() -> Void)?
        page.whenReady = { ready in
            notify = ready
            return { [unowned self] in
                note("stop")
                ready()
            }
        }
        _ = taken()
        modal.show()
        modal.dismiss(.noneDelayed(duration: 0))
        XCTAssertEqual(taken(), ["stop", "unbind", "bind closing", "willDisappear", "stack 0"])
        notify?()
        modal.dismiss()
        XCTAssertEqual(taken(), [])
        XCTAssertNil(modal.rootView.superview)
    }

    func testAModalClosedWhileItIsPresentedLetsGoOfThePageOnce() {
        let modal = modal(animated: false)
        var subscriptions = 0
        var notify: (() -> Void)?
        page.whenReady = { ready in
            subscriptions += 1
            notify = ready
            ready()
            return { [unowned self] in note("stop") }
        }
        _ = taken()
        reacts["didAppear"] = { modal.dismiss(.noneDelayed(duration: 0)) }
        modal.show()
        XCTAssertEqual(taken(), ["willAppear", "place", "focus page", "didAppear", "unbind", "bind closing", "willDisappear", "stack 0", "reveal", "stop"])
        notify?()
        modal.show()
        modal.dismiss()
        XCTAssertEqual(subscriptions, 1)
        XCTAssertEqual(taken(), [])
    }

    func testAModalIsClosedOnceWhoeverAsksAgain() {
        let modal = modal()
        modal.show()
        _ = taken()
        for event in ["stop", "unbind", "willDisappear", "stack 0", "before"] { reacts[event] = { modal.dismiss(.noMorph) { XCTFail("closed again") } } }
        modal.dismiss { [unowned self] in note("before") }
        XCTAssertEqual(taken(), ["stop", "unbind", "bind closing", "willDisappear", "stack 0", "before", "dismiss"])
        keys.closingPress?()
        XCTAssertEqual(taken(), ["focus nothing", "unbind", "didDisappear", "detach"])
    }

    func testAModalNobodyHoldsLeavesTheStackAndItsKeysPassEverythingOn() {
        var modal: LoomDocumentModal? = modal { $0.redirectsMouse = true }
        modal?.show()
        _ = taken()
        modal = nil
        XCTAssertEqual(taken(), ["stop", "stack 0"])
        XCTAssertEqual([keys.any, keys.pointer, keys.escape, keys.enter].map { $0?() }, [.rejected, .rejected, .invokeNext, .invokeNext])
    }

    func testAModalLeavesWhenTheMotionItNamesEnds() {
        for (done, waits) in [("chrome", 0.1), ("box", 0.7), ("content", nil), ("nothing", nil)] as [(String, Double?)] {
            let modal = modal(animated: false)
            modal.show()
            modal.apply(["done": .string(done)])
            modal.dismiss()
            if let waits {
                pass(0)
                pass(waits)
                XCTAssertNotNil(modal.content, done)
                pass(0.2)
            }
            XCTAssertNil(modal.content, done)
        }
    }

    func testAModalLeavesOnceWithoutWaitingForABoxThatDidNotMove() {
        let modal = modal(animated: false)
        modal.show()
        modal.apply(["done": .string("box"), "moveBox": .bool(false)])
        _ = taken()
        modal.dismiss()
        XCTAssertNil(modal.content)
        XCTAssertNil(modal.rootView.superview)
        XCTAssertEqual(taken(), ["stop", "unbind", "bind closing", "willDisappear", "stack 0", "dismiss", "focus nothing", "unbind", "didDisappear", "detach"])
        pass(0)
        pass(1)
        XCTAssertEqual(taken(), [])
    }

    func testMetricsFollowTheInstalledTokens() {
        defer { Modal.installLayoutTokens([:]) }
        XCTAssertEqual(Modal.metrics["morphCorner"]?.asDouble, 10)
        XCTAssertEqual(Modal.metrics["resizeCurve"], .string("easeOut"))
        let modal = modal(animated: false)
        modal.show()
        Modal.installLayoutTokens(["modalMorphCornerRadius": 8, "modalResize": 300])
        XCTAssertEqual(Modal.metrics["morphCorner"]?.asDouble, 8)
        XCTAssertEqual(Modal.metrics["resize"]?.asDouble, 0.3)
        modal.resize(to: CGSize(width: 320, height: 260))
        XCTAssertEqual(page.layouts, ["320x260 0.3"])
    }

    func testThePageIsLaidOutOnlyWhenItsPlaceOrAResizeAsks() {
        let modal = modal(animated: false), size = CGSize(width: 320, height: 260)
        modal.show()
        modal.resize(to: size, values: ["requested": .list([.double(1), .double(1)])])
        modal.resize(to: size, animated: false)
        XCTAssertEqual(page.layouts, ["320x260 0.2"])
        page.view.frame.size = CGSize(width: 50, height: 50)
        modal.apply(["line": .int(0)])
        XCTAssertEqual(page.layouts.count, 1)
        modal.resize(to: size, animated: false)
        modal.apply(["requested": .list([.double(200), .double(100)])], animate: true)
        XCTAssertEqual(page.layouts, ["320x260 0.2", "320x260 0.0", "200x100 0.2"])
    }

    func testTheWindowResizesAModalByItsTraits() {
        let traits: [((inout LoomDocumentModal.Traits) -> Void, [String])] = [
            ({ _ in }, []), ({ $0.placed = true }, ["300x200 false", "300x200 false"]), ({ $0.fullScreen = true }, ["800x600 false", "1000x700 false"])
        ]
        for (change, resizes) in traits {
            let modal = modal(animated: false, change: change)
            modal.show()
            window.root.frame.size = CGSize(width: 1000, height: 700)
            XCTAssertEqual(page.resizes, resizes)
            modal.dismiss(.noneDelayed(duration: 0))
            window.root.frame.size = CGSize(width: 800, height: 600)
        }
    }

    func testAModalOpensUnderAnOverlayThenUnderAFloatingView() {
        let bar = LoomHostView(frame: CGRect(x: 0, y: 0, width: 800, height: 40))
        window.root.addSubview(bar)
        Modal.host.floatsAbove = { $0 === bar }
        let modals = [false, true, false, true].map { modal(animated: false, isOverlay: $0) }
        for modal in modals { modal.show() }
        let roots = modals.map(\.rootView)
        XCTAssertEqual(window.root.subviews.map(ObjectIdentifier.init), [roots[0], bar, roots[2], roots[1], roots[3]].map(ObjectIdentifier.init))
    }

    func testReleasingAWindowClearsItsLayersAndKeepsTheOtherWindow() {
        let first = modal(animated: false)
        first.show()
        let bar = LoomHostView(frame: .zero)
        Modal.host.floatsAbove = { $0 === bar }
        weak var released: LoomViewWindow?
        func openChild() -> Value {
            let child = LoomViewWindow(size: window.root.bounds.size)
            released = child
            child.root.addSubview(bar)
            let id = child.modals.id
            do {
                let sheet = Modal(content: TestModalContent(page.chrome), window: child, animated: false)
                sheet.show()
                let state = window.modals.ask("state", [id, .int(0)])
                XCTAssertEqual(state["active"], .list([sheet.sheet.identity]))
            }
            XCTAssertEqual(window.modals.ask("state", [id, .int(0)])["layers"]?.asList?.count, 1)
            return id
        }
        let id = openChild()
        XCTAssertNil(released)
        XCTAssertEqual(window.modals.ask("state", [id, .int(0)])["layers"], .list([]))
        XCTAssertEqual(window.modals.ask("state", [window.modals.id, .int(0)])["active"], .list([first.sheet.identity]))
        XCTAssertEqual(Modal.presented, [first])
    }

    func testOnlyAVisibleBorderIsGivenToTheMotion() {
        let source = LoomHostView(frame: CGRect(x: 40, y: 500, width: 80, height: 30))
        window.root.addSubview(source)
        var widths: [CGFloat] = []
        Modal.host.morph = { widths.append($0.borderWidth); return nil }
        for line in [1.5, 0] {
            page.border = line
            modal(source: source).show()
        }
        XCTAssertEqual(widths, [1.5, 0])
    }
}
#endif
