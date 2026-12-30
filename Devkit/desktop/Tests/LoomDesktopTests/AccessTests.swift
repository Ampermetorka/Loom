@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class AccessTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 300, height: 200) }

    private func perform(_ screen: Screen, _ label: String, _ action: Access.Action, value: Double = .nan, text: String = "") throws {
        screen.perform(try node(screen, label), action, value: value, text: text)
        screen.frame(size, scale: 1, time: 0)
    }

    func testTheHighlightedRowOfAMenuIsFocused() throws {
        let row = try open("ScrollView { HStack { Text(\"Copy\").onTap { }.accessibility(\"Copy\", role: \"menuItem\") }.id(\"menu.0\") }")
        row.speak(row.element(withId: "menu.0"))
        XCTAssertEqual(row.accessNodes().filter(\.focused).map(\.label), ["Copy"])
    }

    func testAStripNamesItsMovesEarlierAndLaterBeforeItsOtherActions() throws {
        let screen = try open("""
        HStack(spacing: 0) {
            for chip in ["One", "Two"] key chip {
                Text(chip).frame(width: 100, height: 40).accessibilityAction("Open") { emit("open", chip) }
            }.onMove { emit("move", from, to) }
        }
        """)
        XCTAssertEqual(screen.accessNodes().map(\.names), [["Move Later", "Open"], ["Move Earlier", "Open"]])
        try perform(screen, "Two", .named, value: 1)
        try perform(screen, "Two", .named, value: 0)
        XCTAssertEqual(events, ["open Two", "move 1 0"])
        XCTAssertEqual(screen.accessNodes().map(\.label), ["Two", "One"])
        screen.down(CGPoint(x: 100, y: 100), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(screen.accessNodes().map(\.names), [["Open"], ["Open"]])
    }

    func testAnEmbeddedScreenIsReadInPlace() throws {
        let window = try open("VStack(spacing: 0) { Button(\"Back\").frame(width: 200, height: 40); Media(\"screen:child\").frame(width: 200, height: 60); TextField(\"Outer\").frame(width: 200, height: 40) }")
        let child = try open("state taps = 0\nVStack { Button(\"Send \\(taps)\").frame(width: 200, height: 30).onTap { taps += 1 }; TextField(\"Inner\").frame(width: 200, height: 30) }")
        let size = CGSize(width: 200, height: 140)
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        let nodes = window.accessNodes()
        XCTAssertEqual(nodes.map(\.label), ["Back", "Send 0", "Inner", "Outer"])
        XCTAssertEqual(nodes[1].frame, CGRect(x: 0, y: 40, width: 200, height: 30))
        window.perform(nodes[3], .focus, value: 0, text: "")
        window.release(except: child)
        nodes[2].screen?.perform(nodes[2], .focus, value: 0, text: "")
        nodes[1].screen?.perform(nodes[1], .press, value: 0, text: "")
        window.frame(size, scale: 1, time: 0.1)
        let after = window.accessNodes()
        XCTAssertEqual(after.map(\.label), ["Back", "Send 1", "Inner", "Outer"])
        XCTAssertEqual(after.map(\.focused), [false, false, true, false])
    }

    func testABusyViewBlocksTheScreenEmbeddedInIt() throws {
        let window = try open("state waiting = true\nVStack { VStack { Media(\"screen:child\").frame(width: 200, height: 100) }.busy(waiting); Button(\"Stop\").onTap { waiting = false } }")
        let child = try open("VStack { Button(\"Send\").frame(width: 200, height: 40).onTap { emit(\"send\") }.accessibilityAction(\"Later\") { emit(\"later\") } }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        let waiting = try XCTUnwrap(window.accessNodes().first { $0.label == "Send" })
        XCTAssertFalse(waiting.enabled)
        XCTAssertEqual(waiting.allowed, [])
        XCTAssertEqual(waiting.names, [])
        try perform(window, "Stop", .press)
        let ready = try XCTUnwrap(window.accessNodes().first { $0.label == "Send" })
        XCTAssertTrue(ready.enabled)
        XCTAssertTrue(ready.allowed.contains(.press))
        XCTAssertEqual(ready.names, ["Later"])
    }

    func testAPartlyStyledLinkIsOneLink() throws {
        prepareDesktopText()
        let screen = try open("""
        VStack {
            Text("[Read the **full** rules](https://example.com/rules)").markdown()
            Text("See [the **full** rules](https://example.com/rules) or [help](https://example.com/help)").markdown()
            Text("[One](https://example.com/one)[Two](https://example.com/two)").markdown()
        }.onLink { emit("open", url) }
        """)
        let links = screen.accessNodes().filter { $0.role == .link }
        XCTAssertEqual(links.map(\.label), ["Read the full rules", "the full rules", "help", "One", "Two"])
        for link in links { screen.perform(link, .press, value: .nan, text: "") }
        XCTAssertEqual(events, ["rules", "rules", "help", "one", "two"].map { "open https://example.com/" + $0 })
    }
}
