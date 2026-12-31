#if os(Linux) || os(Windows)
import LoomCompiler
import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
@testable import LoomUI
import XCTest

final class RustHostedSearchTests: DesktopStageTextTestCase {
    private let size = CGSize(width: 260, height: 140)

    override func setUp() {
        super.setUp()
        hold(Desktop.drawsFrames, true) { Desktop.drawsFrames = $0 }
        hold(RustHostedPage.isOn, true) { RustHostedPage.isOn = $0 }
        hold(Screen.rustKeys, true) { Screen.rustKeys = $0 }
    }

    private func open(_ source: String, _ read: (LoomView, Screen) throws -> Void) throws {
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(origin: .zero, size: size), trust: .app)
        let screen = try XCTUnwrap(view.surface as? Screen)
        screen.clock.uptime = { 0 }
        defer { screen.unfocus() }
        screen.frame(size, scale: 1, time: 1)
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
        screen.wakeForReading()
        try read(view, screen)
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "")
    }

    private func focus(_ id: String, _ view: LoomView, _ screen: Screen) throws -> Bool {
        screen.focusInput(try XCTUnwrap(view.element(id: id)), selectAll: false)
    }

    func testTheDocumentDistinguishesAnOpenSearchFromTheOneWithTheKeyboard() throws {
        try open("""
        state query = ""
        state other = "old"
        state events = []
        VStack {
            SearchField("Find", text: $query).id("search").onFocus { events = events + [[focused, responder]] }
            SearchField("Other", text: $other).id("other")
        }
        """) { view, screen in
            func events(_ expected: [[Bool]], line: UInt = #line) {
                XCTAssertEqual(view.runtime.value(of: "events"), .list(expected.map { .list($0.map(Value.bool)) }), line: line)
            }
            XCTAssertTrue(try focus("search", view, screen))
            events([[true, true]])
            screen.type("new ")
            XCTAssertEqual(view.runtime.value(of: "query"), .string("new"))
            XCTAssertEqual(screen.typing?.edit.text, "new ")
            screen.key("tab", modifiers: 0)
            events([[true, true], [true, false]])
            XCTAssertEqual(screen.rustFieldElement?.style.id, "other")
            XCTAssertEqual(screen.typing?.edit.text, "old")
            screen.runtime.set("query", .string(""))
            screen.frame(self.size, scale: 1, time: 2)
            events([[true, true], [true, false], [false, false]])
            XCTAssertEqual(screen.rustFieldElement?.style.id, "other")
        }
    }

    func testTheDraftStaysInAFieldWithoutABindingUntilEscape() throws {
        try open("""
        state changes = []
        VStack { SearchField("Find").id("search").onChange { changes = changes + [newValue] } }
        """) { view, screen in
            XCTAssertTrue(try focus("search", view, screen))
            screen.type("one ")
            screen.unfocus()
            XCTAssertFalse(screen.editing)
            XCTAssertTrue(try focus("search", view, screen))
            XCTAssertEqual(screen.typing?.edit.text, "one ")
            screen.type("two")
            screen.key("escape", modifiers: 0)
            XCTAssertFalse(screen.editing)
            XCTAssertEqual(view.runtime.value(of: "changes"), .list([.string("one"), .string("one two"), .string("")]))
        }
    }

    func testAQueryThatTheAppChangesLeavesTheKeyboardInTheOtherField() throws {
        try open("""
        state query = ""
        state open = false
        VStack {
            SearchField("Find", text: $query, chrome: false).id("search").onFocus { open = focused }
            TextField("Name").id("name")
        }
        """) { view, screen in
            XCTAssertTrue(try focus("search", view, screen))
            XCTAssertTrue(try focus("name", view, screen))
            XCTAssertEqual(view.runtime.value(of: "open"), .bool(false))
            for (time, query) in [(2.0, "york"), (3, "")] {
                screen.runtime.set("query", .string(query))
                screen.frame(self.size, scale: 1, time: time)
                XCTAssertEqual(screen.accessNodes().first { $0.label == "Find" }?.value, query)
                XCTAssertEqual(screen.rustFieldElement?.style.id, "name")
            }
        }
    }
}
#endif
