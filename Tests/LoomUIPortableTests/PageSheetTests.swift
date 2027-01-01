#if LOOM_PORTABLE
import LoomApp
import LoomCompiler
@testable import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PageSheetTests: HeldMotionTestCase, PageEvents {
    private typealias Opened = (page: Page, view: LoomView)

    private let window = LoomViewWindow(size: CGSize(width: 800, height: 600))
    private let context = LoomUIContext(theme: .light, localize: { $0 })
    private let place = CGRect(x: 250, y: 200, width: 300, height: 200)
    private var opened: [ObjectIdentifier] = []
    private var heard: [String] = []
    private var answer: LoomApp.Value? = false
    private var closesInReturn = false

    private func hear(_ page: Page, _ event: String) { heard.append("\(opened.lastIndex(of: ObjectIdentifier(page)) ?? opened.count) \(event)") }

    func ready(_ page: Page) { hear(page, "ready") }
    func action(_ page: Page, name: String, arguments: [LoomApp.Value]) {
        hear(page, name == "modal" ? arguments[0].asString ?? "" : name)
        if name == "close" { page.close() }
    }
    func call(_ page: Page, request: Request, library: String, function: String, arguments: [LoomApp.Value]) {
        hear(page, "\(library).\(function)")
        if let answer { XCTAssertNoThrow(try page.reply(to: request, result: .success(answer))) } else if closesInReturn { page.close() }
    }
    func failed(_ page: Page, failure: PageFailure) { XCTFail("\(failure)") }

    private func body() throws -> Document { try LoomCompiler.compile("state text = \"\"\nTextField(\"Name\", text: $text).id(\"field\")", trust: .app) }

    private func open(_ facts: [String: LoomApp.Value] = [:], from button: LoomHostView? = nil) throws -> Opened {
        let document = try LoomCompiler.compile(DocumentModalOrderTests.chrome, trust: .app), content = LoomChildDocument(document: try body(), context: context)
        var shown: LoomView?
        let destination = LoomView.destination(id: "sheet", document: document, context: context, frame: window.root.bounds, trust: .app, over: window) { (view: LoomView) in
            view.childDocuments = ["modal:content": content]
            shown = view
        }
        let page = try LoomModalMorphContext.withSource(button.map { button in { button } }) {
            try LoomApp.open(document: "sheet", in: destination, values: ["requested": .list([.int(300), .int(200)]), "modal": .record(facts)], environment: .init(), events: self)
        }
        opened.append(ObjectIdentifier(page))
        awaitMain()
        return (page, try XCTUnwrap(shown))
    }

    private func set(_ sheet: Opened, _ values: [String: LoomApp.Value]) throws {
        try sheet.page.set(values)
        awaitMain()
    }

    private func finish() {
        pass(0.6, steps: 2)
        awaitMain()
    }

    private func box(_ sheet: Opened) -> CGRect? { sheet.view.subviews.lazy.compactMap { $0 as? LoomPresentationHost }.first?.frame }
    private func types(in view: LoomHostView) -> Bool {
        (window.focusTarget as? LoomViewInput)?.element?.style.id == "field" && window.currentFocus.host?.isInside(view) == true
    }

    private func press(_ key: UInt16) -> [String] {
        heard = []
        return LoomPlatformView.input.offer(HostEvent(.keyDown, in: window, key: key)) ? heard + ["taken"] : heard
    }

    func testTwoSheetsTakeTheKeysInTurnAndGiveTheKeyboardBack() throws {
        let below = LoomView(document: try body(), context: context, frame: window.root.bounds, trust: .app)
        window.root.addSubview(below)
        window.makeFirstResponder(below.firstTextInputResponder())
        let first = try open(["wait": .bool(true), "focus": .bool(false)])
        XCTAssertEqual(window.root.subviews, [below])
        XCTAssertTrue(types(in: below))
        try set(first, ["modal": .record([:])])
        XCTAssertEqual(box(first), place)
        XCTAssertTrue(types(in: first.view))
        finish()
        first.view.frame.size = CGSize(width: 900, height: 700)
        XCTAssertEqual(["bw", "bh"].map { first.view.runtime.value(of: $0) }, [.double(900), .double(700)])

        let second = try open(["closable": .bool(false)])
        finish()
        XCTAssertEqual(window.root.subviews, [below, first.view, second.view])
        XCTAssertTrue(types(in: second.view))
        XCTAssertEqual(press(36), ["1 modal.askReturn"])
        var preview: Opened? = try open(["keys": .bool(false), "focus": .null])
        XCTAssertEqual(window.root.subviews.last, preview?.view)
        XCTAssertEqual(window.root.hitTest(CGPoint(x: 400, y: 300))?.isDescendant(of: second.view), true)
        XCTAssertEqual(press(36), ["1 modal.askReturn"])
        preview = nil
        XCTAssertEqual(window.root.subviews, [below, first.view, second.view])
        try set(second, ["footer": .record(["loading": .bool(true)])])
        XCTAssertEqual(press(36), ["taken"])
        answer = true
        XCTAssertEqual(press(53), ["1 modal.askEscape", "taken"])
        answer = nil
        XCTAssertEqual(press(53), ["1 modal.askEscape", "taken"])
        try set(second, ["modal": .record([:])])
        XCTAssertEqual(press(53), ["1 modal.askEscape", "1 close", "1 closes", "taken"])
        XCTAssertTrue(types(in: first.view))
        XCTAssertEqual(press(36), ["0 modal.askReturn"])
        finish()
        XCTAssertEqual(window.root.subviews, [below, first.view])
        XCTAssertEqual(press(53), ["0 modal.askEscape", "0 close", "0 closes", "taken"])
        XCTAssertTrue(types(in: below))
        finish()
        XCTAssertEqual(window.root.subviews, [below])
        XCTAssertEqual(press(53), [])
        XCTAssertTrue(first.page.closed && second.page.closed)
    }

    func testASheetGrowsFromItsButtonAndReturnsToWhereItIsNow() throws {
        let button = TestMorphSourceView(frame: CGRect(x: 40, y: 500, width: 80, height: 30)), morph = LoomDocumentModal.host.morph
        var flights: [LoomDocumentModal.MorphRequest] = []
        LoomDocumentModal.host.morph = { flights.append($0); return morph($0) }
        defer { LoomDocumentModal.host = .init() }
        button.cornerRadius = 6
        window.root.addSubview(button)
        let sheet = try open(from: button)
        XCTAssertEqual(button.alphaValue, 0)
        pass(2)
        button.frame.origin.x = 170
        sheet.page.close()
        pass(0)
        pass(2)
        XCTAssertEqual(heard.last, "0 closed")
        XCTAssertEqual(window.root.subviews, [button, sheet.view], "what is left of the sheet fades over its button")
        finish()
        XCTAssertEqual(flights.map(\.opening), [true, false])
        XCTAssertEqual(flights.map(\.control), [CGRect(x: 40, y: 500, width: 80, height: 30), CGRect(x: 170, y: 500, width: 80, height: 30)])
        XCTAssertEqual(flights.map(\.modal), [place, place])
        XCTAssertEqual(flights.map(\.controlCornerRadius), [6, 6])
        XCTAssertEqual(button.alphaValue, 1)
        XCTAssertEqual(window.root.subviews, [button])
        XCTAssertTrue(sheet.page.closed)
        let notice = try open(["redirects": .bool(true), "motion": .string("scale")], from: button)
        XCTAssertEqual(button.alphaValue, 1)
        pass(2)
        XCTAssertEqual(box(notice), place)
        notice.page.close()
        finish()
        XCTAssertEqual(flights.count, 2)
        XCTAssertTrue(notice.page.closed)
    }

    func testAWindowThatRoutesKeysHearsWhatThePageAnswered() throws {
        var enter: (() -> KeyHandlerResult)?
        LoomDocumentModal.host.bind = { _, _, keys, _ in enter = keys.enter }
        defer { LoomDocumentModal.host = .init() }
        let sheet = try open()
        func pressed(_ value: Value?) -> KeyHandlerResult? { answer = value; return enter?() }
        XCTAssertEqual([true, false, "next", nil].map(pressed), [.invoked, .rejected, .invokeNext, .rejected])
        try set(sheet, ["done": "nothing"])
        closesInReturn = true
        XCTAssertEqual(pressed(nil), .invoked, "a sheet that Return closed at once took the key")
        XCTAssertTrue(sheet.page.closed)
    }

    func testAPageStaysOpenUntilItsSheetHasLeft() throws {
        let sheet = try open()
        finish()
        sheet.page.close()
        sheet.page.close()
        XCTAssertFalse(sheet.page.closed)
        try set(sheet, ["requested": .list([.int(280), .int(180)])])
        XCTAssertEqual(box(sheet)?.size, CGSize(width: 280, height: 180))
        finish()
        XCTAssertTrue(sheet.page.closed)
        XCTAssertEqual(heard, ["0 opens", "0 appears", "0 modal.askFocus", "0 present", "0 ready", "0 appeared", "0 closes", "0 closed"])
        let still = try open(["animated": .bool(false)])
        still.page.close()
        awaitMain()
        XCTAssertTrue(still.page.closed)
        XCTAssertEqual(window.root.subviews, [])
    }
}
#endif
