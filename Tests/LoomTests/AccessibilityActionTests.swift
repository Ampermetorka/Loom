import LoomCompiler
@testable import LoomCore
import XCTest

final class AccessibilityActionTests: XCTestCase {
    func testNamedActionsKeepTheirIndexAndLeaveOutEmptyNames() throws {
        let runtime = try testPage("""
        state on = true
        state pick = 1
        state name = "Ann"
        Rect().id("view").accessibilityAction([on ? "" : "Install", name]) { }
            .disabled(pick == 2).hidden(pick == 3)
        """)
        let view = try XCTUnwrap(runtime.element("view")), named = LoomNamedAction.offered(by: view)
        XCTAssertEqual(named.map(\.name), ["Ann"])
        let ann = try XCTUnwrap(named.first)
        XCTAssertEqual(ann.index, 1)
        runtime.set("on", .bool(false))
        runtime.flush()
        XCTAssertEqual(LoomNamedAction.offered(by: view).map(\.name), ["Install", "Ann"])
        runtime.set("pick", .int(2))
        runtime.flush()
        XCTAssertEqual(LoomNamedAction.offered(by: view), [])
    }

    func testASingleNameIsOneAction() throws {
        let view = try root("Rect().accessibilityAction(\"Reset\") { }")
        let reset = try XCTUnwrap(LoomNamedAction.offered(by: view).first)
        XCTAssertEqual(reset, LoomNamedAction(name: "Reset", index: 0, action: try XCTUnwrap(view.style.onAccessibilityAction)))
        XCTAssertEqual(LoomNamedAction.offered(by: try root("Rect()")), [])
        XCTAssertEqual(LoomNamedAction.offered(by: try root("Rect().accessibilityAction(\"\") { }")), [])
    }

    func testARowOffersItsSwipesToTheViewsInside() throws {
        let runtime = try testPage("""
        state on = true
        state pick = 1
        HStack {
            VStack { Text("Anna").accessibilityAction("Mute") { }.id("title") }
        }.reveal(leading: [["id": "pin", "title": on ? "Pin" : ""]], trailing: [["id": "mute", "title": "Mute"], ["id": "delete", "title": "Delete"]]) { }
            .disabled(pick == 2).id("row")
        """)
        let row = try XCTUnwrap(runtime.element("row")), title = try XCTUnwrap(runtime.element("title"))
        let inside = try XCTUnwrap(LoomSwipeAction.offered(to: title)), own = try XCTUnwrap(LoomSwipeAction.offered(to: row))
        XCTAssertTrue(inside.row === row && own.row === row)
        XCTAssertEqual(inside.options.map(\.title), ["Pin", "Delete"])
        XCTAssertEqual(own.options.map(\.title), ["Pin", "Mute", "Delete"])
        XCTAssertEqual(LoomSwipeAction.action(for: "mute", of: row), try XCTUnwrap(row.style.onReveal))
        XCTAssertNil(LoomSwipeAction.action(for: "archive", of: row))
        runtime.set("on", .bool(false))
        runtime.flush()
        XCTAssertEqual(LoomSwipeAction.offered(to: row)?.options.map(\.title), ["Mute", "Delete"])
        runtime.set("pick", .int(2))
        runtime.flush()
        XCTAssertNil(LoomSwipeAction.offered(to: title))
        XCTAssertNil(LoomSwipeAction.action(for: "mute", of: row))
    }

    func testCustomActionsKeepTheSpokenOrderAndTheirOriginalArguments() throws {
        let view = try root("""
        Rect().accessibilityAction(["", "Pin"]) { }
            .reveal(leading: [["id": "read", "title": "Read"]], trailing: [["id": "pin", "title": "Pin"]]) { }
        """)
        let moves = ReorderMove.actions(from: 1, in: 0...1, horizontal: false) { _ in "Earlier" }
        let list = LoomAccessibilityActions(for: view, moves: moves, charts: [("More", .page(1))])
        XCTAssertEqual(list.names, ["Earlier", "Read", "More", "Pin"])
        XCTAssertTrue(list.row === view)
        let named = try XCTUnwrap(LoomNamedAction.offered(by: view).first)
        XCTAssertEqual(named.index, 1)
        let expected: [LoomAccessibilityActions.Command] = [.move(-1), .swipe(id: "read", action: try XCTUnwrap(view.style.onReveal)), .chart(.page(1)), .named(named)]
        var calls: [LoomAccessibilityActions.Command] = []
        let actions = list.actions(controls: [.init(name: "Up") { true }]) { command, name in
            XCTAssertEqual(name, list.names[calls.count])
            calls.append(command)
            return true
        }
        XCTAssertEqual(actions.map(\.name), ["Earlier", "Read", "Up", "More", "Pin"])
        XCTAssertTrue(actions.allSatisfy { $0.handler() })
        XCTAssertEqual(calls, expected)
    }

    func testSpokenSwipesUseTheSameFallbackAndFilteringAsTheButtons() throws {
        let view = try root("""
        Rect().reveal(leading: [["id": "Read", "icon": "eye", "color": .red], ["id": "skip", "title": ""]],
            trailing: [["id": "later", "title": "Later", "destructive": true]]) { }
        """)
        let buttons = try XCTUnwrap(LoomSwipeAction.offered(to: view)).options
        let actions = LoomAccessibilityActions(for: view, moves: [], charts: [])
        XCTAssertEqual(actions.names, ["Read", "Later"])
        XCTAssertEqual(buttons.map(\.title), actions.names)
        XCTAssertEqual(buttons.first?.icon, "eye")
        XCTAssertEqual(buttons.last?.destructive, true)
        XCTAssertEqual(LoomSwipeAction.action(for: "skip", of: view), view.style.onReveal)
    }

    func testADisabledViewInsideARowStillOffersTheRowSwipes() throws {
        let runtime = try testPage("""
        HStack {
            Text("Anna").id("title").disabled(true)
        }.reveal(trailing: [["id": "delete", "title": "Delete"]]) { }
        """)
        let title = try XCTUnwrap(runtime.element("title"))
        let swipe = try XCTUnwrap(LoomSwipeAction.offered(to: title))
        XCTAssertEqual(swipe.options.map(\.title), ["Delete"])
    }

    func testOnlySwipesWithButtonsAreOffered() throws {
        XCTAssertNil(LoomSwipeAction.offered(to: try root("Rect()")))
        let dragged = try root("Rect().reveal(trailing: [[\"id\": \"delete\", \"title\": \"Delete\"]], drag: true) { }")
        XCTAssertEqual(LoomSwipeAction.offered(to: dragged)?.options, [])
        XCTAssertNil(LoomSwipeAction.action(for: "delete", of: dragged))
        let disabled = try root("Rect().disabled(true).reveal(trailing: [[\"id\": \"delete\", \"title\": \"Delete\"]]) { }")
        XCTAssertNil(LoomSwipeAction.offered(to: disabled))
        XCTAssertNil(LoomSwipeAction.action(for: "delete", of: disabled))
    }

    func testOnlyATrustedDocumentHasAPressAction() throws {
        let action = try root("Rect().onAccessibilityPress { }")
        XCTAssertNotNil(action.accessibilityPressAction(trust: .app))
        XCTAssertNil(action.accessibilityPressAction(trust: .user))
        XCTAssertNil(action.accessibilityPressAction(trust: .untrusted))
    }
}
