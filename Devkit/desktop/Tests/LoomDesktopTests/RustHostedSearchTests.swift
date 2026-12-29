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

    func testTheAppDistinguishesAnOpenSearchFromTheOneWithTheKeyboard() throws {
        try open("""
        state query = ""
        state other = "old"
        VStack {
            SearchField("Find", text: $query).id("search").onFocus { emit("search", focused, responder) }
            SearchField("Other", text: $other).id("other")
            TextField("Name").id("name")
        }
        """) { view, screen in
            let element = try XCTUnwrap(view.element(id: "search"))
            let find = try XCTUnwrap(view.searchField(for: element))
            let other = try XCTUnwrap(view.searchField(for: try XCTUnwrap(view.element(id: "other"))))
            XCTAssertNil(view.searchField(for: try XCTUnwrap(view.element(id: "name"))))
            XCTAssertEqual(other.query, "old")
            XCTAssertEqual(other.state, .none)
            var duringFocus: [LoomSearchFieldSnapshot] = []
            view.onEmit = { name, _ in
                if name == "search" { duringFocus.append(find.snapshot) }
            }
            find.change(state: .focus, animated: false)
            XCTAssertTrue(find.isResponder)
            XCTAssertEqual(find.state, .focus)
            XCTAssertEqual(duringFocus, [find.snapshot])
            screen.type("new ")
            XCTAssertEqual(find.query, "new")
            XCTAssertEqual(screen.search(in: element)?.text, "new ")
            screen.key("tab", modifiers: 0)
            XCTAssertFalse(find.isResponder)
            XCTAssertEqual(find.state, .focus)
            XCTAssertEqual(screen.search(in: element)?.text, "new ")
            XCTAssertTrue(other.isResponder)
            XCTAssertEqual(duringFocus.last, find.snapshot)
            screen.runtime.set("query", .string(""))
            screen.frame(self.size, scale: 1, time: 2)
            XCTAssertEqual(find.state, .none)
            XCTAssertTrue(other.isResponder)
        }
    }

    func testTheAppReadsAndCancelsTheDraftEvenWithoutABinding() throws {
        try open("""
        state changes = []
        VStack { SearchField("Find").id("search").onChange { changes = changes + [newValue] } }
        """) { view, screen in
            let element = try XCTUnwrap(view.element(id: "search"))
            let field = try XCTUnwrap(view.searchField(for: element))
            field.change(state: .focus, animated: false)
            screen.type("one ")
            XCTAssertEqual(field.query, "one")
            screen.unfocus()
            XCTAssertEqual(field.state, .focus)
            XCTAssertFalse(field.isResponder)
            XCTAssertEqual(screen.search(in: element)?.text, "one ")
            field.setString("one  ")
            XCTAssertEqual(screen.search(in: element)?.text, "one  ")
            XCTAssertTrue(screen.focusInput(element, selectAll: false))
            screen.type("two")
            XCTAssertEqual(field.query, "one  two")
            field.cancelSearch()
            XCTAssertEqual(field.query, "")
            XCTAssertTrue(field.isResponder)
            field.cancelSearch()
            XCTAssertEqual(field.state, .none)
            XCTAssertFalse(field.isResponder)
            XCTAssertEqual(view.runtime.value(of: "changes"), .list([.string("one"), .string("one  two"), .string("")]))
        }
    }

    func testChangingAndDismissingASearchLeavesTheKeyboardInTheOtherField() throws {
        try open("""
        state query = ""
        state changes = []
        VStack {
            SearchField("Find", text: $query, chrome: false).id("search").onChange { changes = changes + [newValue] }
            TextField("Name").id("name")
        }
        """) { view, screen in
            let element = try XCTUnwrap(view.element(id: "search"))
            let field = try XCTUnwrap(view.searchField(for: element))
            field.change(state: .focus, animated: false)
            field.setString("new \nyork ")
            XCTAssertEqual(field.query, "new york")
            XCTAssertEqual(view.runtime.value(of: "query"), .string("new york"))
            XCTAssertTrue(screen.focusInput(try XCTUnwrap(view.element(id: "name")), selectAll: false))
            field.setString("york ")
            XCTAssertEqual(screen.search(in: element)?.text, "york ")
            XCTAssertEqual(field.state, .focus)
            XCTAssertFalse(field.isResponder)
            field.cancel(true)
            XCTAssertEqual(field.state, .none)
            XCTAssertEqual(field.query, "")
            XCTAssertTrue(screen.editing)
            XCTAssertEqual(view.runtime.value(of: "changes"), .list([.string("new york"), .string("york"), .string("")]))
        }
    }
}
#endif
