@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomUI
import XCTest

final class SensitiveSpeechTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 300, height: 200) }

    private func spoken(_ screen: Screen, _ readsSensitive: Bool) -> [String] {
        screen.accessNodes(readsSensitive: readsSensitive).map { [$0.label, $0.value].filter { !$0.isEmpty }.joined(separator: ": ") }
    }

    func testASensitiveTextIsReadOnlyWhileAScreenReaderRuns() throws {
        let screen = try open("""
        VStack {
            Text("Code")
            Text("amber leaf").accessibility(role: "sensitive")
            HStack { Text("river"); Text("stone") }.accessibility(role: "sensitive")
        }
        """)
        XCTAssertEqual(spoken(screen, false), ["Code"])
        XCTAssertEqual(screen.accessNodes(readsSensitive: true).map(\.role), [.text, .text, .text])
        XCTAssertEqual(spoken(screen, true), ["Code", "amber leaf", "river, stone"])
        XCTAssertEqual(spoken(screen, false), ["Code"])
    }

    func testTheUnknownStateReadsNothing() throws {
        let screen = try open(#"VStack { Text("Code"); Text("amber leaf").accessibility(role: "sensitive") }"#)
        XCTAssertEqual(screen.accessNodes().map(\.label), ["Code"])
    }

    func testARowReadsItsSensitiveTextByTheSameRule() throws {
        let screen = try open("""
        state on = true
        VStack {
            HStack { Text("Code"); Text("amber leaf").accessibility(role: "sensitive") }.onTap { emit("copy") }
            Toggle(isOn: $on) { Text("river stone").accessibility(role: "sensitive") }
        }
        """)
        XCTAssertEqual(spoken(screen, false), ["Code", ""])
        XCTAssertEqual(spoken(screen, true), ["Code: amber leaf", "river stone"])
    }

    func testAFocusedControlInASensitiveViewFollowsTheRule() throws {
        let screen = try open("""
        HStack {
            Text("Phrase")
            HStack { Button { Text("amber leaf") }.onTap { emit("copy") }.id("copy") }.accessibility(role: "sensitive")
        }.onTap { emit("open") }
        """)
        for _ in 0..<2 { screen.key("tab", modifiers: 0) }
        XCTAssertEqual(screen.focused?.style.id, "copy")
        XCTAssertEqual(spoken(screen, false), ["Phrase"])
        XCTAssertEqual(spoken(screen, true), ["Phrase: amber leaf", "amber leaf"])
    }

    func testASecretTextIsReadOnlyWhileAScreenReaderRuns() throws {
        let screen = try open("""
        VStack {
            Text("ignored").secretText("word", format: "2. %@")
            HStack { Text("Phrase"); Text("ignored").secretText("word") }.onTap { emit("copy") }
        }
        """)
        XCTAssertFalse(spoken(screen, true).joined().contains("ignored"))
        screen.setSecretText("amber", for: "word")
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(spoken(screen, false), ["Phrase"])
        XCTAssertEqual(spoken(screen, true), ["2. amber", "Phrase: amber"])
        XCTAssertFalse("\(screen.accessNodes(readsSensitive: false).map { ($0.label, $0.value, $0.help) })".contains("amber"))
        screen.setSecretText(nil, for: "word")
        screen.frame(size, scale: 1, time: 2)
        XCTAssertFalse(spoken(screen, true).joined().contains("amber"))
    }

    func testASecureFieldGivesNothingWhileAScreenReaderRuns() throws {
        let screen = try open("""
        state code = "amber leaf"
        VStack {
            TextField("Password", text: $code).secure()
            TextField("Hidden", text: $code).secure().accessibility(role: "sensitive")
        }
        """)
        let nodes = screen.accessNodes(readsSensitive: true)
        XCTAssertEqual(nodes.map(\.label), ["Password", "Hidden"])
        XCTAssertTrue(nodes.allSatisfy { $0.value.isEmpty && $0.text == nil })
    }

    func testSecretTextsAreToldAsTheirRowsReadThem() throws {
        let screen = try open("""
        VStack {
            Text("ignored").secretText("head")
            Button { Text("river") }.onTap { emit("a") }
            Button { Text("river") }.onTap { emit("b") }
            HStack { Text("Phrase"); Text("ignored").secretText("first") }.onTap { emit("c") }
            HStack { Text("ignored").secretText("first"); Text("ignored").secretText("second") }.onTap { emit("d") }
            Text("ignored").secretText("first")
            Text("ignored").secretText("none")
            Text("amber")
            Text("Group")
            Button { Text("ignored").secretText("first") }.onTap { emit("e") }
            Button { Text("amber") }.onTap { emit("f") }
        }
        """)
        for (name, text) in [("head", "CANYON"), ("first", "amber"), ("second", " \n\u{00A0}maple\u{200B} ")] { screen.setSecretText(text, for: name) }
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(spoken(screen, true), ["CANYON", "Canyon, river", "river", "Phrase: amber", "amber: maple", "amber", "amber", "Group", "Group, amber", "amber"])
        let hidden = "\(screen.accessNodes(readsSensitive: false).map { ($0.label, $0.value, $0.help) })"
        for text in ["CANYON", "Canyon", "maple", "\u{E000}"] { XCTAssertFalse(hidden.contains(text), text) }
        screen.setSecretText(nil, for: "first")
        XCTAssertFalse(spoken(screen, true).joined().contains("\u{E000}"))
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(spoken(screen, true), ["CANYON", "Canyon, river", "river", "Phrase", "maple", "amber", "Group", "", "amber"])
    }

    func testProtectedContentIsToldWithoutAScreenReader() throws {
        let screen = try open("""
        VStack {
            VStack { Text("guarded words"); Button("Guarded") { emit("a") } }.preventsCapture()
            Text("guarded action").onTextAction { }.preventsCapture()
            Text("ignored").secretText("word").onTextAction { }
            Text("role words").accessibility(role: "sensitive")
        }
        """)
        screen.setSecretText("amber", for: "word")
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(spoken(screen, false), ["guarded words", "Guarded", "guarded action"])
        XCTAssertEqual(spoken(screen, true), ["guarded words", "Guarded", "guarded action", "amber", "role words"])
        let bare = try open(#"VStack { Text("river"); Text("guarded words").preventsCapture() }"#)
        XCTAssertEqual(spoken(bare, false), ["river"])
        XCTAssertEqual(spoken(bare, true), ["river", "guarded words"])
    }

    func testASecretKeepsItsTrailingChevron() throws {
        let screen = try open(#"VStack { HStack { Text("Phrase"); Text("ignored").secretText("word") }.onTap { emit("a") } }"#)
        screen.setSecretText("amber \u{203A}", for: "word")
        screen.frame(size, scale: 1, time: 1)
        XCTAssertEqual(spoken(screen, true), ["Phrase: amber \u{203A}"])
    }

    func testAPlaceholderIsFilledOnceAndOnlyForItsOwnReading() {
        let own = "\u{E000}7.3\u{E001}", other = "\u{E000}8.3\u{E001}", gone = "\u{E000}7.4\u{E001}"
        XCTAssertEqual(LoomSpokenContent.recite("a \(own), \(other) \(gone)b", 7, [3: own]), "a \(own), \(other) b")
    }

    func testADeclinedPageReadsNothingAndReadsAgainOnceItDraws() throws {
        let screen = try open(#"VStack { Text("river"); Button { Text("stone") }.onTap { emit("a") } }"#)
        XCTAssertEqual(spoken(screen, false), ["river", "stone"])
        screen.leavingOutProtected { screen.frame(size, scale: 1, time: 1) }
        XCTAssertFalse(screen.drawsRustPage)
        XCTAssertEqual(screen.fallbackReason, "protected surface")
        XCTAssertEqual(spoken(screen, false), [])
        screen.frame(size, scale: 1, time: 2)
        XCTAssertEqual(spoken(screen, false), ["river", "stone"])
    }

    func testAScreenReaderFocusesASecretFieldAndIsOfferedNoPress() throws {
        let screen = try open(#"VStack { TextField("Secret").secretField("password").id("pin") }"#)
        let field = LoomSecretField()
        screen.bindSecretField("password", field)
        screen.frame(size, scale: 1, time: 1)
        let node = try XCTUnwrap(screen.accessNodes(readsSensitive: true).first)
        XCTAssertEqual(node.role, .secret)
        XCTAssertFalse(node.allowed.contains(.press))
        screen.perform(node, .press, value: .nan, text: "")
        screen.frame(size, scale: 1, time: 2)
        screen.type("q")
        XCTAssertEqual(field.text, "")
        screen.perform(node, .focus, value: .nan, text: "")
        screen.frame(size, scale: 1, time: 2)
        screen.type("zq7")
        screen.frame(size, scale: 1, time: 3)
        XCTAssertEqual(field.text, "zq7")
        XCTAssertFalse("\(screen.accessNodes(readsSensitive: true).map { ($0.label, $0.value, $0.help) })".contains("zq7"))
    }
}
