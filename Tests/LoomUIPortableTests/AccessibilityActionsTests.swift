@testable import LoomCore
@testable import LoomUI
import XCTest

final class AccessibilityActionsTests: XCTestCase {
    private func host(_ view: String) throws -> AccessibilityHostStub {
        try AccessibilityHostStub("VStack { \(view).id(\"view\") }")
    }

    func testNamedActionsKeepTheirIndexAndLeaveOutEmptyNames() throws {
        let host = try host("Rect().accessibilityAction([on ? \"\" : \"Install\", name]) { chosen = \"\\(action)\" }.disabled(pick == 2).hidden(pick == 3)")
        let view = try host.element(), named = LoomNamedAction.offered(by: view)
        XCTAssertEqual(named.map(\.name), ["Ann"])
        let ann = try XCTUnwrap(named.first)
        XCTAssertEqual(ann.index, 1)
        host.change("on", .bool(false))
        XCTAssertEqual(LoomNamedAction.offered(by: view).map(\.name), ["Install", "Ann"])
        host.change("pick", .int(2))
        XCTAssertEqual(LoomNamedAction.offered(by: view), [])
    }

    func testASingleNameIsOneAction() throws {
        let host = try host("Rect().accessibilityAction(\"Reset\") { on = false }"), view = try host.element()
        let reset = try XCTUnwrap(LoomNamedAction.offered(by: view).first)
        XCTAssertEqual(reset, LoomNamedAction(name: "Reset", index: 0, action: try XCTUnwrap(view.style.onAccessibilityAction)))
        XCTAssertEqual(LoomNamedAction.offered(by: try self.host("Rect()").element()), [])
        XCTAssertEqual(LoomNamedAction.offered(by: try self.host("Rect().accessibilityAction(\"\") { on = false }").element()), [])
    }

    func testARowOffersItsSwipesToTheViewsInside() throws {
        let host = try AccessibilityHostStub("""
        HStack {
            VStack { Text("Anna").accessibilityAction("Mute") { on = false }.id("title") }
        }.reveal(leading: [["id": "pin", "title": on ? "Pin" : ""]], trailing: [["id": "mute", "title": "Mute"], ["id": "delete", "title": "Delete"]]) { chosen = action }
            .disabled(pick == 2).id("row")
        """)
        let row = try host.element("row"), title = try host.element("title")
        let inside = try XCTUnwrap(LoomSwipeAction.offered(to: title)), own = try XCTUnwrap(LoomSwipeAction.offered(to: row))
        XCTAssertTrue(inside.row === row && own.row === row)
        XCTAssertEqual(inside.options.map(\.title), ["Pin", "Delete"])
        XCTAssertEqual(own.options.map(\.title), ["Pin", "Mute", "Delete"])
        XCTAssertEqual(LoomSwipeAction.action(for: "mute", of: row), try XCTUnwrap(row.style.onReveal))
        XCTAssertNil(LoomSwipeAction.action(for: "archive", of: row))
        host.change("on", .bool(false))
        XCTAssertEqual(LoomSwipeAction.offered(to: row)?.options.map(\.title), ["Mute", "Delete"])
        host.change("pick", .int(2))
        XCTAssertNil(LoomSwipeAction.offered(to: title))
        XCTAssertNil(LoomSwipeAction.action(for: "mute", of: row))
    }

    func testOnlySwipesWithButtonsAreOffered() throws {
        XCTAssertNil(LoomSwipeAction.offered(to: try host("Rect()").element()))
        let dragged = try host("Rect().reveal(trailing: [[\"id\": \"delete\", \"title\": \"Delete\"]], drag: true) { chosen = action }").element()
        XCTAssertEqual(LoomSwipeAction.offered(to: dragged)?.options, [])
        XCTAssertNil(LoomSwipeAction.action(for: "delete", of: dragged))
    }
}
