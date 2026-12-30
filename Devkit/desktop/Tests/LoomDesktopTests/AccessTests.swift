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

    func testPagerDoesNotOfferOrEditAnInactiveField() throws {
        let screen = try open("""
        state page = 0
        state name = "Ann"
        Pager(selection: $page) {
            VStack { TextField("First", text: $name) }
            VStack { TextField("Second") }
        }
        """)
        XCTAssertEqual(screen.accessNodes().map(\.label), ["First"])
        let first = try XCTUnwrap(screen.accessNodes().first { $0.label == "First" })
        screen.change(0) { $0.set("page", .int(1)) }
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(screen.accessNodes().map(\.label), ["Second"])
        screen.perform(first, .focus, value: .nan, text: "")
        XCTAssertFalse(screen.editing)
        try perform(screen, "Second", .focus)
        screen.perform(first, .edit, value: .nan, text: "Bob")
        XCTAssertEqual(screen.accessNodes().first(where: \.focused)?.label, "Second")
        screen.change(0) { $0.set("page", .int(0)) }
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(screen.accessNodes().first?.value, "Ann")
    }

    func testControlsReportAndTakeValues() throws {
        let screen = try open("""
        state volume = 40
        state name = "Ann"
        state secret = "pass"
        VStack {
            Slider(value: $volume, min: 0, max: 100, step: 10).accessibilityLabel("Volume")
            TextField("Name", text: $name)
            TextField("Password", text: $secret).secure()
        }
        """)
        try perform(screen, "Volume", .increment)
        XCTAssertEqual(screen.accessNodes()[0].range?.value, 50)
        try perform(screen, "Volume", .edit, value: 500)
        XCTAssertEqual(screen.accessNodes()[0].range?.value, 100)
        try perform(screen, "Name", .edit, text: "Bob")
        let nodes = screen.accessNodes()
        XCTAssertEqual(nodes[1].value, "Bob")
        XCTAssertTrue(nodes[1].focused)
        XCTAssertEqual(nodes[2].role, .secret)
        XCTAssertEqual(nodes[2].value, "")
        XCTAssertFalse(nodes[2].allowed.contains(.edit))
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

    func testAMoveStopsAtAFixedRowThatIsNotBuiltYet() throws {
        let screen = try open("""
        state fixed = -1
        ScrollView {
            List(spacing: 0) {
                for row in range(100) key row { Text("\\(row)").frame(width: 300, height: 40).moveDisabled(row == fixed) }.onMove { emit("move", from, to) }
            }
        }
        """)
        let built = screen.accessNodes().count
        XCTAssertLessThan(built, 100)
        screen.change(0) { $0.set("fixed", .int(built)) }
        screen.frame(size, scale: 1, time: 1)
        try perform(screen, "\(built - 1)", .named, value: 1)
        XCTAssertEqual(events, [])
        try perform(screen, "\(built - 1)", .named, value: 0)
        XCTAssertEqual(events, ["move \(built - 1) \(built - 2)"])
    }

    func testDisabledAndRemovedSegmentsRefuseShowMenu() throws {
        let screen = try open("""
        state titles = ["All", "Missed"]
        state off = false
        Segments(titles: titles, selected: 0).disabled(off).onMenu { emit("menu", segment) }
        """)
        let nodes = screen.accessNodes()
        screen.change(0) { $0.set("titles", .list([.string("All")])) }
        screen.frame(size, scale: 1, time: 1)
        for node in nodes { screen.perform(node, .menu, value: .nan, text: "") }
        XCTAssertEqual(events, ["menu 0"])

        screen.change(0) { $0.set("off", .bool(true)) }
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(screen.accessNodes().map(\.allowed), [.reveal])
        try perform(screen, "All", .menu)
        XCTAssertEqual(events, ["menu 0"])
    }

    func testTabKeepsTheFieldInsideTheContentInsets() throws {
        let screen = try open("""
        ScrollView { VStack(spacing: 0) { TextField("First").frame(height: 40); Rect().frame(width: 10, height: 300); TextField("Last").frame(height: 40); Rect().frame(width: 10, height: 300) } }.contentInsets(bottom: 50).fillWidth().fillHeight()
        """)
        for _ in 0..<2 {
            screen.key("tab", modifiers: 0)
            screen.frame(size, scale: 1, time: 0)
        }
        let field = try XCTUnwrap(screen.accessNodes().first { $0.focused })
        XCTAssertEqual(field.label, "Last")
        XCTAssertEqual(field.frame.maxY, 142)
    }

    func testRevealShowsALinkInsideTheContentInsets() throws {
        prepareDesktopText()
        let screen = try open("""
        ScrollView { VStack(spacing: 0) { Text(spans: [["text": "Read the "], ["text": "rules", "link": "https://example.com/rules"]]).frame(width: 300, height: 200); Rect().frame(width: 10, height: 500) } }.contentInsets(top: 130).fillWidth().fillHeight()
        """)
        func link() throws -> CGRect { try XCTUnwrap(screen.accessNodes().first { $0.label == "rules" }).frame }
        XCTAssertEqual(try link(), .zero)
        try perform(screen, "rules", .reveal)
        XCTAssertEqual(try link().maxY, 200, accuracy: 0.01)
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

    func testASecretFieldKeepsItsText() throws {
        let screen = try open("VStack { TextField(\"Password\").secretField(\"password\").frame(width: 200, height: 40) }")
        screen.frame(CGSize(width: 200, height: 100), scale: 1, time: 0)
        screen.setText("password", "hunter")
        XCTAssertTrue(screen.focus(on: "password"))
        screen.frame(CGSize(width: 200, height: 100), scale: 1, time: 0.1)
        let node = try XCTUnwrap(screen.accessNodes().first)
        XCTAssertEqual(node.role, .secret)
        XCTAssertEqual(node.value, "")
    }

    func testABusyControlIsReadAsLoading() throws {
        let screen = try open("""
        state waiting = true
        state on = true
        state level = 0.5
        state name = "Ann"
        VStack {
            VStack {
                Button("Send").onTap { }.busy(waiting)
                HStack { Text("Members") }.onTap { }.accessibility(label: "Members", value: "3")
                Toggle(isOn: $on).accessibilityLabel("Sound")
                Slider(value: $level).accessibilityLabel("Volume")
                Slider(value: $level).accessibility("Level", value: "half").busy(waiting)
                TextField("Name", text: $name).onTap { }
                Text("Plain")
            }.busy(waiting)
            Button("Stop").onTap { waiting = false }
        }
        """)
        func values() -> [String] { screen.accessNodes().map { "\($0.label): \($0.value)" } }
        XCTAssertEqual(values(), ["Send: Loading", "Members: 3, Loading", "Sound: ", "Volume: ", "Level: half, Loading", "Name: Ann", "Plain: ", "Stop: "])
        screen.environment.strings["VoiceOver.Common.Loading"] = "Lädt"
        XCTAssertEqual(values().prefix(2), ["Send: Lädt", "Members: 3, Lädt"])
        try perform(screen, "Stop", .press)
        XCTAssertEqual(values(), ["Send: ", "Members: 3", "Sound: ", "Volume: ", "Level: half", "Name: Ann", "Plain: ", "Stop: "])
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
