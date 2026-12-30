@testable import LoomDesktop
@_spi(LoomDesktop) @testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class FieldTests: DesktopTextTestCase {
    private final class Measurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: 40, height: 16) }
        func imageSize(_ element: Element) -> CGSize { .zero }
    }

    private func open(_ source: String) throws -> (LoomLayoutSession, Field) {
        let session = LoomLayoutSession(document: try LoomCompiler.compile(source), measurer: Measurer())
        var found: Element?
        session.layout(in: CGSize(width: 300, height: 100)).forEachDescendant { if Field.takes($0) { found = $0 } }
        return (session, Field(try XCTUnwrap(found), session: 1, since: 0))
    }

    private func type(_ text: String, into field: Field, _ session: LoomLayoutSession) {
        _ = field.editor.event(.commitText, text, cursor: 1, session: 1)
        if let saved = field.unsaved(), let element = field.element { session.runtime.writeBinding(element, .string(saved)) }
        _ = session.layout(in: CGSize(width: 300, height: 100))
        _ = field.sync()
    }

    func testUnboundFieldKeepsTypedText() throws {
        let (session, field) = try open("""
        VStack { TextField("Name") }
        """)
        type("ab", into: field, session)
        XCTAssertEqual(field.edit.text, "ab")
    }

    private func nameScreen(width: CGFloat = 300) throws -> Screen {
        try open(#"VStack { TextField("Name").id("name") }"#, size: CGSize(width: width, height: 100))
    }

    private func focusedField(_ screen: Screen, _ id: String, afterFocus: () -> Void = {}) throws -> Field {
        var focused: Field?
        screen.onFieldSync = { field, _ in focused = field }
        XCTAssertTrue(screen.focus(on: id))
        afterFocus()
        return try XCTUnwrap(focused)
    }

    func testEquivalentReplacementReachesTheHostOnce() throws {
        let screen = try nameScreen()
        screen.setText("name", "e\u{301}")
        var changes: [[UInt16]] = []
        screen.typed = { _, text, _ in changes.append(Array(text.utf16)) }
        for _ in 0..<2 {
            XCTAssertTrue(screen.focus(on: "name", selectAll: true))
            screen.type("\u{e9}")
        }
        XCTAssertEqual(Array(screen.text("name").utf16), [0xe9])
        XCTAssertEqual(changes, [[0xe9]])
    }

    func testReturnHandsASecretFieldToTheHost() throws {
        let screen = try open(#"VStack { TextField("Password").secretField("password") }"#, size: CGSize(width: 300, height: 100))
        var submitted: [String] = []
        screen.submitted = { submitted.append("\($0) \($1)") }
        _ = try focusedField(screen, "password") { screen.type("hunter") }
        screen.key("enter", modifiers: 0)
        XCTAssertEqual(submitted, ["password hunter"])
    }

    func testFieldRejectsTextItsAllowPatternDoesNotMatch() throws {
        let (session, field) = try open("""
        state amount = ""
        VStack { TextField("Amount", text: $amount).allow("[0-9.,]") }
        """)
        type("12", into: field, session)
        field.edit.select(0..<2)
        type("abc", into: field, session)
        field.edit.replace(with: "abc")
        field.edit.mark(with: "abc")
        field.edit.unmark()
        XCTAssertEqual(field.edit.text, "12")
        XCTAssertEqual(field.edit.selection, 0..<2)
    }

    func testBoundFieldShowsAValueRestoredByItsAction() throws {
        let (session, field) = try open("""
        state code = ""
        VStack { TextField("Code", text: $code).onChange { if code == "1234" { code = "123" } } }
        """)
        type("123", into: field, session)
        type("4", into: field, session)
        XCTAssertEqual(field.edit.text, "123")
    }

    private func tabForm(middleHidden: Bool, focusable: Bool) throws -> Screen {
        try open("""
        state hidden = \(middleHidden)
        state include = \(focusable)
        VStack {
            TextField("First").id("first")
            VStack { TextField("Middle").id("middle").focusable(\(focusable)) }.hidden(hidden)
            VStack { TextField("Last").id("last") }.focusable(include)
        }
        """, size: CGSize(width: 300, height: 200))
    }

    private func tab(_ screen: Screen, back: Bool = false) -> String? {
        screen.key("tab", modifiers: back ? 1 : 0)
        return screen.accessNodes().first(where: \.focused)?.label
    }

    func testFocusSkipsFieldsInsideHiddenContainers() throws {
        let screen = try tabForm(middleHidden: true, focusable: true)
        XCTAssertFalse(screen.focus(on: "middle"))
        XCTAssertTrue(screen.focus(on: "first"))
        XCTAssertEqual(tab(screen), "Last")
        XCTAssertTrue(screen.focus(on: "last"))
        XCTAssertEqual(tab(screen, back: true), "First")

        screen.change(0) { $0.set("hidden", .bool(false)) }
        screen.frame(screen.size, scale: 1, time: 1)
        XCTAssertTrue(screen.focus(on: "middle"))
        screen.change(0) { $0.set("hidden", .bool(true)) }
        screen.frame(screen.size, scale: 1, time: 2)
        XCTAssertFalse(screen.editing)
    }

    func testTabSkipsOptedOutFieldsWithoutBlockingExplicitFocus() throws {
        let screen = try tabForm(middleHidden: false, focusable: false)
        XCTAssertFalse(screen.hasMultipleFields)
        XCTAssertTrue(screen.focus(on: "last"))
        XCTAssertEqual(tab(screen, back: true), "First")
        XCTAssertEqual(tab(screen), "First")

        screen.change(0) { $0.set("include", .bool(true)) }
        screen.frame(screen.size, scale: 1, time: 1)
        XCTAssertTrue(screen.hasMultipleFields)
        XCTAssertEqual(tab(screen), "Last")
        XCTAssertEqual(tab(screen, back: true), "First")
        XCTAssertTrue(screen.focus(on: "middle"))
        screen.frame(screen.size, scale: 1, time: 2)
        XCTAssertEqual(screen.rustFieldElement?.style.id, "middle")
        XCTAssertEqual(screen.accessNodes().first(where: \.focused)?.label, "Middle")
    }

    func testFocusOnlyVisitsTheSelectedPagerPage() throws {
        let size = CGSize(width: 300, height: 200)
        let screen = try open("""
        state page = 0
        on check() { emit("current", focusedField) }
        Pager(selection: $page) {
            VStack { TextField("First").id("first") }
            VStack { TextField("Second").id("second") }
        }
        """, size: size)
        func current(tab modifiers: UInt32? = nil) -> String? {
            if let modifiers { screen.key("tab", modifiers: modifiers) }
            screen.send("check")
            return events.last
        }
        XCTAssertFalse(screen.hasMultipleFields)
        XCTAssertFalse(screen.focus(on: "second"))
        XCTAssertTrue(screen.focus(on: "first"))
        XCTAssertEqual(current(tab: 0), "current first")
        XCTAssertEqual(current(tab: 1), "current first")

        screen.change(0) { $0.set("page", .int(1)) }
        screen.frame(size, scale: 1, time: 1)
        XCTAssertFalse(screen.editing)
        XCTAssertEqual(current(), "current ")
        XCTAssertFalse(screen.focus(on: "first"))
        XCTAssertTrue(screen.focus(on: "second"))
        XCTAssertEqual(current(tab: 1), "current second")
    }

    func testFocusLeavesAnInactiveAlternative() throws {
        let screen = try open("""
        ViewThatFits {
            VStack { TextField("Wide").id("wide") }.frame(minWidth: 500)
            TextField("Narrow").id("narrow")
        }
        """, size: CGSize(width: 300, height: 100))
        XCTAssertFalse(screen.focus(on: "wide"))
        XCTAssertTrue(screen.focus(on: "narrow"))
        screen.frame(CGSize(width: 600, height: 100), scale: 1, time: 1)
        XCTAssertFalse(screen.editing)
        XCTAssertTrue(screen.focus(on: "wide"))
    }

    func testAPressOnTheTitleBarKeepsTheFieldFocused() throws {
        let screen = try nameScreen(width: 200)
        XCTAssertTrue(screen.focus(on: "name"))
        screen.click(CGPoint(x: 100, y: -10))
        XCTAssertTrue(screen.editing)
        screen.down(CGPoint(x: 100, y: 90), button: 0, clicks: 1, modifiers: 0)
        XCTAssertFalse(screen.editing)
    }

    func testAPressBesideAFieldFocusesIt() throws {
        let size = CGSize(width: 200, height: 120)
        let screen = try open("""
        VStack(spacing: 0) {
            HStack(spacing: 0) { Rect().frame(width: 50, height: 40); TextField("Name").id("name").frame(width: 150, height: 40) }
            HStack(spacing: 0) { Rect().frame(width: 50, height: 40); TextField("Off").id("off").disabled(true).frame(width: 150, height: 40) }
            Rect().frame(width: 200, height: 40).onTap { emit("tap") }
        }
        """, size: size)
        func click(_ y: CGFloat) -> UInt32? { screen.click(CGPoint(x: 20, y: y)); return screen.editorSession }
        let session = try XCTUnwrap(click(20))
        XCTAssertEqual((screen.rustFieldElement ?? screen.painter.field?.element)?.style.id, "name")
        XCTAssertEqual(click(20), session)
        XCTAssertNil(click(60))
        XCTAssertNotNil(click(20))
        XCTAssertNil(click(100))
    }

    func testAPressAroundAnEmbeddedScreenEndsItsEditing() throws {
        let size = CGSize(width: 200, height: 100)
        let window = try Screen(document: LoomCompiler.compile("Media(\"screen:child\").padding(20).frame(width: 200, height: 100)"), title: "", size: size, state: [:])
        let child = try Screen(document: LoomCompiler.compile("VStack { TextField(\"Name\").id(\"name\") }"), title: "", size: size, state: [:])
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        XCTAssertTrue(child.focus(on: "name"))
        window.down(CGPoint(x: 5, y: 5), button: 0, clicks: 1, modifiers: 0)
        XCTAssertFalse(child.editing)
    }

    func testFocusedFieldTracksTheNearestIdAndClearsOnBlur() throws {
        let size = CGSize(width: 300, height: 200)
        let screen = try open("""
        state query = ""
        state locked = false
        state shown = true
        on check() { emit("current", focusedField) }
        VStack {
            SearchField("Search", text: $query).id("search").disabled(locked)
                .onFocus { emit("focus", focused, focusedField) }
            if shown { VStack { TextField("Name") }.id("group") }
            TextField("Password").secretField("password")
            Text("[" + focusedField + "]")
        }
        """, size: size)
        XCTAssertTrue(screen.focus(on: "search"))
        XCTAssertTrue(screen.focus(on: "search"))
        screen.frame(size, scale: 1, time: 0.1)
        XCTAssertEqual(screen.accessNodes().last?.label, "[search]")
        screen.key("tab", modifiers: 0)
        screen.send("check")
        screen.key("tab", modifiers: 0)
        XCTAssertTrue(screen.editing)
        screen.send("check")
        screen.key("tab", modifiers: 1)
        screen.send("check")
        screen.key("escape", modifiers: 0)
        screen.send("check")
        XCTAssertEqual(events, ["focus true search", "focus false ", "current group", "current ", "current group", "current "])
        events.removeAll()
        XCTAssertTrue(screen.focus(on: "search"))
        screen.change(0) { $0.set("locked", .bool(true)) }
        screen.frame(size, scale: 1, time: 1)
        screen.key("tab", modifiers: 0)
        screen.send("check")
        screen.change(0) { $0.set("shown", .bool(false)) }
        screen.frame(size, scale: 1, time: 2)
        screen.frame(size, scale: 1, time: 3)
        XCTAssertEqual(screen.accessNodes().last?.label, "[]")
        screen.send("check")
        XCTAssertEqual(events, ["focus true search", "focus false ", "current group", "current "])
    }

    private func pageNote(_ note: String, _ options: String = "", kind: String = "TextField") throws -> (Screen, TypedField) {
        let screen = try open("""
        state note = "\(note)"
        VStack { \(kind)("Note", text: $note)\(options).id("note").fillWidth() }
        """, size: CGSize(width: 300, height: 400))
        XCTAssertTrue(screen.focus(on: "note"))
        screen.frame(screen.size, scale: 1, time: 0)
        return (screen, try XCTUnwrap(screen.typing))
    }

    func testSelectingEverythingFinishesAComposition() throws {
        let (screen, field) = try pageNote("")
        let actions: [(String, () -> Void)] = [("tab", { screen.key("tab", modifiers: 0) }), ("shift-tab", { screen.key("tab", modifiers: 1) }), ("focus", { XCTAssertTrue(screen.focus(on: "note", selectAll: true)) })]
        for (action, select) in actions {
            field.select(0..<field.edit.length)
            screen.type("hello")
            screen.edit(1, session: field.session, range: nil, text: "ni", selected: nil)
            XCTAssertEqual(field.edit.marked, 5..<7, action)
            select()
            XCTAssertNil(field.edit.marked, action)
            XCTAssertEqual(field.edit.selected, "helloni", action)
            XCTAssertEqual(screen.runtime.value(of: "note")?.asString, "helloni", action)
            screen.edit(0, session: field.session, range: nil, text: "x", selected: nil)
            XCTAssertEqual(field.edit.text, "x", action)
        }
        screen.edit(1, session: field.session, range: nil, text: "ni", selected: nil)
        screen.perform(try XCTUnwrap(screen.accessNodes().first(where: \.focused)), .edit, value: .nan, text: "new")
        XCTAssertEqual(field.edit.text, "new")
        XCTAssertNil(field.edit.marked)
    }

    func testWordDeletionStopsAtTheLineBreak() throws {
        for (key, caret, mac) in [("backspace", 5, "two"), ("delete", 3, "one")] {
            let screen = try open("state note = \"\"\nVStack { TextField(\"Note\", text: $note).lineLimit(4).id(\"note\").fillWidth() }", ["note": .string("one\r\ntwo")])
            XCTAssertTrue(screen.focus(on: "note"))
            screen.frame(size, scale: 1, time: 0)
            let field = try XCTUnwrap(screen.typing)
            field.select(caret..<caret)
            screen.key(key, modifiers: 18)
            XCTAssertEqual(field.edit.text, LoomSystem.current == .mac ? mac : "onetwo")
        }
    }

    func testDraggingAfterADoubleClickSelectsWholeWords() throws {
        let (screen, field) = try pageNote("one two three four")
        let start = try point(screen, field.session, on: 5)
        for (letter, selected, caret) in [(5, "two", 7), (9, "two three", 13), (6, "two", 7), (1, "one two", 0), (17, "two three four", 18)] {
            let end = try point(screen, field.session, on: letter)
            screen.click(start)
            screen.down(start, button: 0, clicks: 2, modifiers: 0)
            screen.move(CGPoint(x: 299, y: end.y), held: true)
            screen.move(end, held: true)
            XCTAssertEqual(field.edit.selected, selected)
            XCTAssertEqual(field.edit.caret, caret)
            screen.up(end, button: 0, clicks: 2, modifiers: 0)
            screen.move(start, held: false)
            XCTAssertEqual(field.edit.selected, selected)
        }
    }

    func testSearchSelectsAndDeletesTheLastWordWithoutSpaces() throws {
        for (prefix, word) in [("", "今天"), ("我们周末去公园", "散步"), ("漢字を", "読む")] {
            let (screen, field) = try pageNote(prefix + word, kind: "SearchField")
            screen.key("end", modifiers: 0)
            screen.key("left", modifiers: 19)
            XCTAssertEqual(field.edit.selected, word)
            screen.key("left", modifiers: 0)
            screen.key("delete", modifiers: 18)
            XCTAssertEqual(field.edit.text, prefix)
        }
    }

    func testWordsOfALanguageWithoutSpacesAreTakenOneByOne() throws {
        for words in [["เรา", "ไป", "เที่ยว", "ทะเล", "กัน", "ไหม"], ["今天", "很好"], ["カタカナ", "と", "東京"], ["iPhone", "手机", "15"], ["漢字", "를"], ["example.com", "今"]] {
            let text = words.joined(), (screen, field) = try pageNote("go " + text + ", ok")
            let stops = words.indices.map { 3 + words[...$0].joined().utf16.count }
            field.select(3..<3)
            for stop in stops {
                screen.key("right", modifiers: 18)
                XCTAssertEqual(field.edit.caret, stop, text)
            }
            for stop in stops.dropLast().reversed() + [3, 0] {
                screen.key("left", modifiers: 18)
                XCTAssertEqual(field.edit.caret, stop, text)
            }
            for (word, stop) in zip(words, stops) {
                let letter = try point(screen, field.session, on: stop - 1)
                for clicks in 1...2 { screen.down(letter, button: 0, clicks: clicks, modifiers: 0) }
                screen.up(letter, button: 0, clicks: 2, modifiers: 0)
                XCTAssertEqual(field.edit.selected, word)
            }
            field.select(stops[words.count - 1]..<stops[words.count - 1])
            screen.key("backspace", modifiers: 18)
            XCTAssertEqual(field.edit.text, "go " + words.dropLast().joined() + ", ok")
        }
    }

    func testCommandRightStaysAtTheEndOfAWrappedLine() throws {
        // Cmd with the arrows is the Mac's way to the ends; elsewhere Ctrl+Home and End do the same.
        let isMac = LoomSystem.current == .mac
        let command: UInt32 = isMac ? 8 | 16 : 16
        let text = String(repeating: "é", count: 80)
        let (screen, field) = try pageNote(text, ".lineLimit(4)")
        screen.key(isMac ? "up" : "home", modifiers: command)
        screen.key("end", modifiers: 0)
        let end = field.edit.caret
        XCTAssertGreaterThan(end, 0)
        XCTAssertLessThan(end, field.edit.length)
        let rect = try XCTUnwrap(screen.caret(field.session, end..<end))
        screen.key(isMac ? "up" : "home", modifiers: command)
        screen.key(isMac ? "right" : "end", modifiers: isMac ? command : 0)
        XCTAssertEqual(field.edit.caret, end)
        XCTAssertEqual(screen.caret(field.session, end..<end), rect)
        screen.key("backspace", modifiers: command)
        XCTAssertEqual(field.edit.text, (text as NSString).substring(from: end))
    }

    private func noteScreen(_ note: String, _ options: String = "") throws -> (Screen, Field) {
        let screen = try open("""
        state note = "\(note)"
        VStack { TextField("Note", text: $note)\(options).id("note").fillWidth() }
        """, size: CGSize(width: 300, height: 400))
        return (screen, try focusedField(screen, "note"))
    }

    private func point(_ screen: Screen, _ session: UInt32, on letter: Int, _ part: CGFloat = 0.5) throws -> CGPoint {
        let left = try XCTUnwrap(screen.caret(session, letter..<letter)), right = try XCTUnwrap(screen.caret(session, letter + 1..<letter + 1))
        return CGPoint(x: left.minX + (right.minX - left.minX) * part, y: left.midY)
    }

    func testAGrowingFieldIsAsTallAsTheLinesItDraws() throws {
        for padding in ["", ".padding(leading: 30)", ".padding(h: 16)"] {
            for width in stride(from: 120, through: 200, by: 2) {
                let screen = try open("""
                state note = "hello wonderful world of things"
                VStack { TextField("Note", text: $note).lineLimit(4)\(padding).id("note").frame(width: \(width)) }
                """, size: CGSize(width: 300, height: 200))
                screen.wakeHostedPage()
                let field = try element(screen, "note"), layout = FieldLayout(field, screen.type, field: nil, texts: screen.painter.texts)
                XCTAssertEqual(layout.overflow, 0, "\(width) \(padding)")
                XCTAssertEqual(Double(field.frame.height), max(28, Double(layout.block.lines) * layout.block.height + 12), "\(width) \(padding)")
            }
        }
    }

    private func layout(_ screen: Screen, _ field: Field) throws -> FieldLayout {
        FieldLayout(try XCTUnwrap(field.element), screen.type, field: field, texts: screen.painter.texts)
    }

    private func caret(_ screen: Screen, _ field: Field) throws -> CGRect { try layout(screen, field).caret(field.edit.caret) }

    private struct Seen: Equatable, CustomStringConvertible {
        let offset: Int, x: Int, y: Int
        var description: String { "\(offset)@\(x),\(y)" }
        func isSpot(of other: Seen) -> Bool { y == other.y && abs(x - other.x) <= 1 }
    }

    func testAHostSetsTheInsetOfSingleLineFields() throws {
        let document = try LoomCompiler.compile("""
        state code = "+44"
        VStack(alignment: .leading, spacing: 0) {
            TextField("", text: $code).id("code").frame(width: 34, height: 28)
            TextField("", text: $code).lineLimit(3).id("note").frame(width: 34, height: 40)
        }
        """)
        for (inset, start) in [(nil, 10.0), (0, 2), (4, 6)] as [(CGFloat?, Double)] {
            let screen = try Screen(document: document, title: "", size: CGSize(width: 100, height: 80), state: [:])
            if let inset { screen.textFieldInset = inset }
            screen.frame(screen.size, scale: 1, time: 0)
            func layout(_ id: String) throws -> FieldLayout {
                FieldLayout(try XCTUnwrap(screen.element(withId: id)), screen.type, field: nil, texts: screen.painter.texts)
            }
            let code = try layout("code"), note = try layout("note")
            XCTAssertEqual(code.left, start)
            XCTAssertEqual(Double(code.area.width), 34 - start * 2)
            XCTAssertEqual(note.left, 10)
            XCTAssertEqual(code.textWidth <= Double(code.area.width), start == 2)
        }
    }

    func testAPasswordDoesNotShowItsWords() throws {
        let (screen, field) = try noteScreen("correct horse", ".secure()")
        let bullet = try point(screen, field.session, on: 3)
        for clicks in 1...2 { screen.down(bullet, button: 0, clicks: clicks, modifiers: 0) }
        XCTAssertEqual(field.edit.selected, "correct horse")
        screen.up(bullet, button: 0, clicks: 2, modifiers: 0)
        screen.key("end", modifiers: 0)
        screen.key("left", modifiers: 18)
        XCTAssertEqual(field.edit.caret, 0)
        screen.key("right", modifiers: 18)
        XCTAssertEqual(field.edit.caret, 13)
        screen.key("backspace", modifiers: 18)
        XCTAssertEqual(field.edit.text, "")
    }

    func testAScreenReaderReadsTheEditMenuOfAnEmbeddedScreen() throws {
        let child = try open("""
        state note = "one two"
        VStack { TextField("Note", text: $note).id("note").fillWidth() }
        """, size: CGSize(width: 300, height: 400))
        XCTAssertTrue(child.focus(on: "note"))
        child.frame(child.size, scale: 1, time: 0)
        let field = try XCTUnwrap(child.typing), size = CGSize(width: 400, height: 460)
        let window = try Screen(document: LoomCompiler.compile("ZStack(alignment: .topLeading) { Media(\"screen:child\").frame(width: 300, height: 400).margin(leading: 100, top: 50) }"),
                                title: "", size: size, state: [:])
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        let page = try XCTUnwrap(window.accessNodes().first)
        XCTAssertEqual(page.label, "Note")
        field.select(0..<3)
        window.down(try point(child, field.session, on: 1), button: 1, clicks: 1, modifiers: 0)
        let menu = try XCTUnwrap(child.openMenu), nodes = window.accessNodes()
        XCTAssertEqual(nodes.map(\.label), menu.rows.map(\.title))
        XCTAssertEqual(nodes.map(\.role), menu.rows.map { _ in .menuItem })
        XCTAssertEqual(nodes.filter(\.enabled).map(\.label), ["Cut", "Copy", "Paste", "Delete", "Select All"])
        XCTAssertEqual(nodes.first?.frame, menu.rows.first?.frame)
        XCTAssertTrue(child.takes("down", modifiers: 0))
        XCTAssertEqual(window.accessNodes().filter(\.focused).map(\.label), ["Cut"])
        child.perform(page, .edit, value: .nan, text: "x")
        XCTAssertEqual(field.edit.text, "one two")
        for label in ["Undo", "Select All"] {
            XCTAssertNotNil(child.openMenu)
            let node = try XCTUnwrap(nodes.first { $0.label == label })
            node.screen?.perform(node, .press, value: .nan, text: "")
        }
        XCTAssertNil(child.openMenu)
        XCTAssertEqual(field.edit.selected, "one two")
        XCTAssertEqual(window.accessNodes().map(\.label), ["Note"])
        window.down(try point(child, field.session, on: 1), button: 1, clicks: 1, modifiers: 0)
        XCTAssertNotNil(child.openMenu)
        window.makeWay()
        XCTAssertNil(child.openMenu)
    }

    func testWrappedFieldEdgesUseOriginalTextOffsets() throws {
        let typesetter = try Typesetter(palette: Palette(file: nil, name: "Day"), images: Images(icons: nil, media: nil))
        for secure in [false, true] {
            let (session, field) = try open("""
            VStack { TextField("Message").secure(\(secure)).lineLimit(5).frame(width: 96) }
            """)
            let element = try XCTUnwrap(field.element)
            let text = String(repeating: secure ? "👩‍👧a" : "éé", count: 48)
            type(text, into: field, session)
            let layout = FieldLayout(element, typesetter, field: field, texts: FieldTexts())
            let block = layout.block
            guard block.lines > 1 else { return XCTFail("Expected wrapped text") }
            let stride = (secure ? "•" : "é").utf8.count
            let firstEnd = text.prefix(block.end(0) / stride).utf16.count
            let lastStart = text.prefix(block.start(block.lines - 1) / stride).utf16.count
            XCTAssertEqual(layout.edge(0, end: true).offset, firstEnd)
            XCTAssertEqual(layout.edge(text.utf16.count, end: false).offset, lastStart)
        }
    }

    func testARightClickOnEitherHalfOfASelectedLetterKeepsTheSelection() throws {
        let screen = try open("""
        state note = "one two"
        VStack { TextField("Note", text: $note).id("note").fillWidth() }
        """, size: CGSize(width: 300, height: 400))
        XCTAssertTrue(screen.focus(on: "note"))
        screen.frame(screen.size, scale: 1, time: 0)
        let field = try XCTUnwrap(screen.typing)
        for (letter, part, kept) in [(0, 0.25, true), (2, 0.25, true), (2, 0.75, true), (3, 0.25, false), (6, 0.75, false)] {
            field.select(0..<3)
            screen.frame(screen.size, scale: 1, time: 0)
            screen.down(try point(screen, field.session, on: letter, part), button: 1, clicks: 1, modifiers: 0)
            XCTAssertEqual(field.edit.selected, kept ? "one" : "")
            XCTAssertEqual(screen.openMenu?.enabled.contains(.copy), kept)
            screen.key("escape", modifiers: 0)
        }
    }

    func testHostReplacementInvalidatesTheColumnAtTheSameOffset() throws {
        let (_, field) = try open("""
        VStack { TextField("Name").id("name") }
        """)
        XCTAssertTrue(field.sync(text: "\u{e9}ab"))
        field.edit.place(3)
        field.place(FieldSpot(offset: 3, line: 0, column: 24))
        XCTAssertNotNil(field.spot)
        field.edit.select(0..<field.edit.length)
        field.edit.replace(with: "e\u{301}ab")
        field.edit.place(3)
        XCTAssertEqual(field.edit.caret, 3)
        XCTAssertNil(field.spot)
    }

    func testTheCaretPlacesOfALineAreMadeOnceForAllArrowPresses() throws {
        let screen = try open("""
        state note = "Meet שלום כהן at 10:30"
        VStack { TextField("Note", text: $note).id("note").frame(width: 300) }
        """, size: CGSize(width: 340, height: 240))
        screen.frame(screen.size, scale: 1, time: 0)
        let e = try element(screen, "note"), field = Field(e, texts: screen.painter.texts, session: 1, since: 0)
        func layout() -> FieldLayout { FieldLayout(e, screen.type, field: field, texts: screen.painter.texts) }
        func right() {
            if let spot = layout().beside(field.edit.caret, right: true) { field.place(spot) }
        }
        field.edit.place(0)
        for _ in 0..<12 { right() }
        _ = layout().caret(field.edit.caret)
        let original = layout()
        XCTAssertEqual(original.measuredLines, 1)
        field.edit.replace(with: "x")
        right()
        let typed = layout()
        XCTAssertFalse(typed.block === original.block)
        XCTAssertEqual(typed.measuredLines, 1)
    }

    func testDraggingPastTheEdgeReachesTheEndOfALineOfTwoDirections() throws {
        for (note, from, to) in [("שלום abc", 286, -12), ("abc שלום", 11, 312)] {
            for options in ["", ".lineLimit(4)"] {
                let screen = try open("""
                state note = "\(note)"
                VStack { TextField("Note", text: $note)\(options).id("note").fillWidth() }
                """, size: CGSize(width: 300, height: 400))
                XCTAssertTrue(screen.focus(on: "note"))
                screen.frame(screen.size, scale: 1, time: 0)
                let field = try XCTUnwrap(screen.typing)
                let caret = try XCTUnwrap(screen.caret(field.session, 0..<0))
                screen.down(CGPoint(x: CGFloat(from), y: caret.midY), button: 0, clicks: 1, modifiers: 0)
                XCTAssertEqual(field.edit.caret, 0, note + options)
                screen.move(CGPoint(x: CGFloat(to), y: caret.midY), held: true)
                XCTAssertEqual(field.edit.selected, note, options)
                screen.up(CGPoint(x: CGFloat(to), y: caret.midY), button: 0, clicks: 1, modifiers: 0)
            }
        }
    }
}
