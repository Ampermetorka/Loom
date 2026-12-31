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
}
