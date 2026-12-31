import AppKit
import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class SearchTests: XCTestCase {
    private static let source = """
    state q = ""
    state hint = "Search"
    state locked = false
    state loading = false
    state shown = true
    state seen = []
    state events = []
    ZStack(alignment: .topLeading) {
        if shown {
            SearchField(hint, text: $q, loading: loading).id("q").disabled(locked).frame(width: 300, height: 30).margin(leading: 20, top: 30)
                .onChange { seen = seen + [newValue] }.onFocus { events = events + [[focused, responder]] }
        }
    }.frame(width: 400, height: 100)
    """

    private struct Screen {
        let window: NSWindow, view: LoomView, field: LoomLineFieldControl
        var input: NSTextView { field.input }
        var responds: Bool { window.firstResponder === input }
        var frame: CGRect { view.element(id: "q").map(view.rect) ?? .zero }

        func value(_ name: String) -> Value? { view.updateNow(); return view.runtime.value(of: name) }

        func set(_ name: String, _ value: Value) { view.runtime.set(name, value); view.updateNow() }

        @discardableResult
        func command(_ selector: Selector) -> Bool {
            defer { view.updateNow() }
            return field.textView(input, doCommandBy: selector)
        }

        func type(_ text: String) { input.insertText(text, replacementRange: input.selectedRange()); view.updateNow() }

        func mark(_ text: String) {
            input.setMarkedText(text, selectedRange: NSRange(location: (text as NSString).length, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
            view.updateNow()
        }

        func send(_ type: NSEvent.EventType, _ x: CGFloat) {
            let point = CGPoint(x: frame.minX + x, y: frame.midY)
            let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                           context: nil, eventNumber: 1, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0)!
            if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
            view.updateNow()
        }

        func click(_ x: CGFloat) { send(.leftMouseDown, x); send(.leftMouseUp, x) }

        var spoken: LoomAccessibilityElement? { view.accessibilityChildren()?.compactMap { $0 as? LoomAccessibilityElement }.first }
    }

    private let magnifier: CGFloat = 18, cross: CGFloat = 282

    private func make(_ source: String = SearchTests.source, id: String = "q") throws -> Screen {
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 400, height: 100))
        let view = LoomView(document: try Document(data: LoomCompiler.compile(source).encoded()), frame: CGRect(x: 0, y: 0, width: 400, height: 100))
        window.contentView = view
        view.updateNow()
        addTeardownBlock { window.close() }
        return Screen(window: window, view: view, field: try XCTUnwrap(view.searchField(for: try XCTUnwrap(view.element(id: id)))))
    }

    private func focused(_ source: String = SearchTests.source) throws -> Screen {
        let screen = try make(source)
        XCTAssertTrue(screen.view.focusField(id: "q"))
        screen.view.updateNow()
        return screen
    }

    private let escape = #selector(NSResponder.cancelOperation(_:)), enter = #selector(NSResponder.insertNewline(_:))

    func testVisualSearchSelectionAndComposedCharacters() throws {
        guard #available(macOS 27.0, *) else { throw XCTSkip() }
        let screen = try focused(), input = screen.input
        screen.type("שָׁלוֹם")
        let storage = try XCTUnwrap(input.textStorage)
        XCTAssertEqual((storage.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle)?.alignment, .right)
        let first = (input.string as NSString).rangeOfComposedCharacterSequence(at: 0)
        input.setSelectedRange(NSRange(location: 0, length: 0))
        func move(_ selector: Selector) { XCTAssertTrue(screen.command(selector)) }
        move(#selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertEqual(input.selectedRange(), first)
        move(#selector(NSResponder.moveLeftAndModifySelection(_:)))
        XCTAssertGreaterThan(input.selectedRange().length, first.length)
        move(#selector(NSResponder.moveRightAndModifySelection(_:)))
        XCTAssertEqual(input.selectedRange(), first)
        move(#selector(NSResponder.moveRight(_:)))
        XCTAssertEqual(input.selectedRange(), NSRange(location: 0, length: 0))
        move(#selector(NSResponder.moveLeft(_:)))
        XCTAssertEqual(input.selectedRange().location, first.length)
        input.selectAll(nil)
        screen.type("abc אבג def")
        input.setSelectedRange(NSRange(location: 0, length: 0))
        var stops = [0]
        for _ in 0..<storage.length {
            move(#selector(NSResponder.moveRight(_:)))
            stops.append(input.selectedRange().location)
        }
        XCTAssertEqual(stops.last, storage.length)
        XCTAssertTrue(zip(stops, stops.dropFirst()).contains(where: { $0 > $1 }))
        input.selectAll(nil)
        screen.type("abc")
        XCTAssertFalse(screen.command(#selector(NSResponder.moveLeft(_:))))
    }

    func testHostPrimaryPointerCanConsumeControlClickBeforeTheDefaultMenu() throws {
        let document = try Document(data: LoomCompiler.compile("""
        Rect().frame(width: 80, height: 30).fill(.text).onMenu { emit("menu") }
        """).encoded())
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 400, height: 100))
        defer { window.close() }
        let view = LoomView(document: document, frame: CGRect(x: 0, y: 0, width: 80, height: 30))
        window.contentView = view
        view.updateNow()
        var events: [String] = []
        view.onEmit = { action, _ in events.append(action) }
        let point = CGPoint(x: 20, y: 15)

        func controlClick() throws {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseDragged, .leftMouseUp] {
                let event = try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [.control],
                                                            timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                            eventNumber: 1, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1))
                switch type {
                case .leftMouseDown: view.mouseDown(with: event)
                case .leftMouseDragged: view.mouseDragged(with: event)
                default: view.mouseUp(with: event)
                }
            }
        }

        try controlClick()
        XCTAssertEqual(events, ["menu"])
        view.onHostPrimaryPointer = { _, _ in false }
        try controlClick()
        XCTAssertEqual(events, ["menu", "menu"])
        var intercepted: [NSEvent.EventType] = []
        view.onHostPrimaryPointer = { event, location in
            XCTAssertTrue(event.modifierFlags.contains(.control))
            XCTAssertEqual(location, point)
            intercepted.append(event.type)
            return true
        }
        try controlClick()
        XCTAssertEqual(events, ["menu", "menu"])
        XCTAssertEqual(intercepted, [.leftMouseDown, .leftMouseDragged, .leftMouseUp])
    }

    func testOnlyTheTextViewIsNativeAndItIsHiddenUntilTheFieldOpens() throws {
        let screen = try make(), input = screen.input
        XCTAssertEqual(screen.view.subviews, [input])
        XCTAssertTrue(input.isHidden)
        if #available(macOS 12.0, *) { XCTAssertNil(input.textLayoutManager) }
        XCTAssertEqual(screen.field.frame, screen.frame)
        XCTAssertEqual(screen.field.state, .none)
        XCTAssertTrue(screen.view.focusField(id: "q"))
        screen.view.updateNow()
        XCTAssertFalse(input.isHidden)
        XCTAssertEqual(screen.field.state, .focus)
        XCTAssertEqual(input.frame, CGRect(x: 20 + 33, y: 30 + 7, width: 233, height: 21))
        XCTAssertEqual(input.accessibilityPlaceholderValue(), "Search")
        screen.type("a")
        XCTAssertNil(input.accessibilityPlaceholderValue())
        XCTAssertEqual(input.frame, CGRect(x: 20 + 33, y: 30 + 7, width: 233, height: 21))
    }

    func testComposedTextReachesTheDocumentUntilItIsCancelledOrCommitted() throws {
        let screen = try focused()
        screen.mark("ni")
        XCTAssertTrue(screen.input.hasMarkedText())
        XCTAssertEqual(screen.value("q"), .string("ni"))
        XCTAssertNil(screen.input.accessibilityPlaceholderValue())
        XCTAssertFalse(screen.command(escape))
        screen.mark("")
        XCTAssertEqual(screen.value("q"), .string(""))
        XCTAssertEqual(screen.input.accessibilityPlaceholderValue(), "Search")
        screen.mark("ka")
        screen.input.insertText("か", replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertFalse(screen.input.hasMarkedText())
        XCTAssertEqual(screen.value("q"), .string("か"))
        XCTAssertTrue(screen.responds)
    }

    func testEscapeClearsAndClosesAndReturnKeepsTheQuery() throws {
        let screen = try focused()
        screen.type("x")
        XCTAssertTrue(screen.command(enter))
        XCTAssertEqual([screen.input.string, screen.field.query], ["x", "x"])
        XCTAssertTrue(screen.responds)
        XCTAssertTrue(screen.command(escape))
        XCTAssertEqual(screen.value("q"), .string(""))
        XCTAssertEqual(screen.input.string, "")
        XCTAssertEqual(screen.field.state, .none)
        XCTAssertFalse(screen.responds)
        XCTAssertTrue(screen.input.isHidden)
    }

    func testNewlinesAndALeadingBlankAreRejected() throws {
        let screen = try focused()
        for text in ["\n", " "] {
            screen.type(text)
            XCTAssertEqual([screen.input.string, screen.field.reply.text], ["", ""], text.debugDescription)
        }
        XCTAssertEqual(screen.value("seen"), .list([]))
        for text in ["a", " ", "b"] { screen.type(text) }
        XCTAssertEqual(screen.value("q"), .string("a b"))
    }

    func testPressesOpenTheFieldClearTheQueryAndCloseIt() throws {
        let screen = try make()
        screen.click(150)
        XCTAssertTrue(screen.responds)
        screen.type("bridge")
        XCTAssertEqual(screen.value("q"), .string("bridge"))
        screen.click(cross)
        XCTAssertEqual([screen.field.query, screen.value("q")?.asString], ["", ""])
        XCTAssertTrue(screen.responds)
        screen.type("abc")
        screen.set("loading", .bool(true))
        screen.click(cross)
        XCTAssertEqual(screen.field.query, "")
        screen.set("loading", .bool(false))
        screen.click(cross)
        XCTAssertEqual(screen.field.state, .none)
        XCTAssertFalse(screen.responds)
    }

    func testTheDocumentHearsTheQueryAndTheKeyboard() throws {
        let screen = try focused()
        for text in ["h", "i", " "] { screen.type(text) }
        XCTAssertTrue(screen.window.makeFirstResponder(nil))
        XCTAssertEqual(screen.value("seen"), .list([.string("h"), .string("hi")]))
        XCTAssertEqual(screen.value("events"), .list([.list([.bool(true), .bool(true)]), .list([.bool(true), .bool(false)])]))
        screen.field.cancel(false)
        XCTAssertEqual(screen.value("events"), .list([.list([.bool(true), .bool(true)]), .list([.bool(true), .bool(false)]), .list([.bool(false), .bool(false)])]))
    }

    func testResigningClosesOnlyAnEmptyField() throws {
        let screen = try make()
        XCTAssertTrue(screen.window.makeFirstResponder(screen.input))
        XCTAssertEqual(screen.field.state, .focus)
        screen.window.makeFirstResponder(nil)
        XCTAssertEqual(screen.field.state, .none)
        screen.window.makeFirstResponder(screen.input)
        screen.type("q")
        screen.window.makeFirstResponder(nil)
        XCTAssertEqual(screen.field.state, .focus)
        XCTAssertFalse(screen.input.isHidden)
    }

    func testAFieldThatGaveTheKeyboardAwayDoesNotTakeItBackWhileThePageIsBusy() throws {
        let screen = try focused(), page = try XCTUnwrap(screen.view.rustPage)
        page.isWorking = true
        XCTAssertTrue(screen.window.makeFirstResponder(nil))
        screen.field.refresh()
        XCTAssertFalse(screen.responds)
        page.isWorking = false
        screen.set("hint", .string("Find"))
        XCTAssertFalse(screen.responds)
        XCTAssertEqual(screen.field.state, .none)
        screen.click(150)
        XCTAssertTrue(screen.responds)
    }

    func testClickingTheMagnifierRefocusesANonemptyField() throws {
        let screen = try focused()
        screen.type("bridge")
        let other = NSTextView(frame: NSRect(x: 0, y: 0, width: 100, height: 24))
        screen.view.addSubview(other)
        XCTAssertTrue(screen.window.makeFirstResponder(other))
        XCTAssertEqual(screen.field.state, .focus)
        screen.click(magnifier)
        XCTAssertTrue(screen.responds)
        XCTAssertEqual(screen.field.query, "bridge")
        XCTAssertTrue(screen.window.makeFirstResponder(other))
        screen.click(cross)
        XCTAssertEqual(screen.field.query, "")
    }

    func testTheWheelOverAFieldScrollsThePage() throws {
        let screen = try make("""
        state q = ""
        Scroll { VStack(spacing: 0) { SearchField("Search", text: $q).id("q").frame(height: 30); Rect().frame(height: 400) } }.id("list").frame(width: 400, height: 100)
        """)
        let point = CGPoint(x: screen.frame.midX, y: screen.frame.midY), wheel = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: -20, wheel2: 0, wheel3: 0)!
        let place = screen.window.convertPoint(toScreen: screen.view.convert(point, to: nil))
        wheel.location = CGPoint(x: place.x, y: NSScreen.screens[0].frame.maxY - place.y)
        screen.view.scrollWheel(with: NSEvent(cgEvent: wheel)!)
        XCTAssertEqual(try XCTUnwrap(screen.view.element(id: "list")).scrollOffset.y, 20)
    }

    func testVoiceOverReadsAnIdleFieldAndTheTextViewOnceItIsOpen() throws {
        let screen = try make(), field = try XCTUnwrap(screen.spoken)
        XCTAssertEqual(field.accessibilityRole(), .textField)
        XCTAssertEqual(field.accessibilitySubrole(), .searchField)
        XCTAssertEqual(field.accessibilityLabel(), "Search")
        XCTAssertTrue(field.accessibilityParent() as AnyObject? === screen.view)
        XCTAssertTrue(field.accessibilityPerformPress())
        screen.view.updateNow()
        XCTAssertEqual(screen.field.state, .focus)
        XCTAssertNil(screen.spoken)
        XCTAssertEqual(screen.view.accessibilityChildren()?.map { $0 as AnyObject === screen.input }, [true])
        XCTAssertEqual(screen.input.accessibilityRole(), .textField)
        XCTAssertEqual(screen.input.accessibilitySubrole(), .searchField)
        XCTAssertEqual(screen.input.accessibilityLabel(), "Search")
        screen.command(escape)
        let next = try XCTUnwrap(screen.spoken)
        next.setAccessibilityFocused(true)
        screen.view.updateNow()
        XCTAssertEqual(screen.field.state, .focus)
    }

    func testTheSpokenLabelFollowsThePlaceholder() throws {
        let screen = try make()
        screen.set("hint", .string("Suche"))
        XCTAssertEqual(screen.input.accessibilityLabel(), "Suche")
        XCTAssertEqual(screen.input.accessibilityPlaceholderValue(), "Suche")
        XCTAssertEqual(screen.spoken?.accessibilityLabel(), "Suche")
    }

    func testSettingTheValueThroughAccessibilityRunsTheSearchWithNewlinesAsSpaces() throws {
        let screen = try make(), field = try XCTUnwrap(screen.spoken)
        XCTAssertTrue(field.isAccessibilitySelectorAllowed(#selector(NSView.setAccessibilityValue(_:))))
        field.setAccessibilityValue("folders")
        XCTAssertEqual(screen.value("q"), .string("folders"))
        XCTAssertEqual(screen.field.state, .focus)
        let input = screen.input
        input.setAccessibilityValue("pass\ncode")
        XCTAssertEqual([input.string, screen.value("q")?.asString], ["pass code", "pass code"])
        input.accessibilitySetValue("lock", forAttribute: .value)
        XCTAssertEqual(screen.value("q"), .string("lock"))
        field.setAccessibilityValue(NSAttributedString(string: "a\nb\n"))
        XCTAssertEqual([input.string, screen.value("q")?.asString], ["a b ", "a b"])
    }

    func testSettingTheValueOnAnUnfocusedInputRunsTheSearch() throws {
        let screen = try make()
        screen.input.setAccessibilityValue("pass\ncode")
        XCTAssertEqual(screen.value("q"), .string("pass code"))
        XCTAssertEqual(screen.value("seen"), .list([.string("pass code")]))
        XCTAssertFalse(screen.responds)
    }

    func testCopyCutAndPasteKeepTheQueryOnOneLine() throws {
        let saved = NSPasteboard.general.string(forType: .string)
        defer {
            NSPasteboard.general.clearContents()
            if let saved { NSPasteboard.general.setString(saved, forType: .string) }
        }
        let screen = try focused(), input = screen.input
        screen.type("abcd")
        input.setSelectedRange(NSRange(location: 1, length: 2))
        input.copy(nil)
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "bc")
        for (text, query) in [("x\ny", "ax yd"), ("one\r\ntwo", "ax yone twod")] {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            input.paste(nil)
            XCTAssertEqual(screen.value("q"), .string(query))
            XCTAssertEqual(input.selectedRange(), NSRange(location: (query as NSString).length - 1, length: 0))
        }
        input.selectAll(nil)
        input.cut(nil)
        XCTAssertEqual(NSPasteboard.general.string(forType: .string), "ax yone twod")
        XCTAssertEqual(screen.value("q"), .string(""))
        XCTAssertEqual(screen.field.state, .focus)
    }

    func testTheMenuOfTheTextViewEditsTheQuery() throws {
        let screen = try focused()
        screen.type("abc")
        screen.input.selectAll(nil)
        let point = CGPoint(x: screen.frame.minX + 40, y: screen.frame.midY)
        let event = try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: screen.view.convert(point, to: nil), modifierFlags: [], timestamp: 0, windowNumber: screen.window.windowNumber,
                                                    context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
        XCTAssertTrue(screen.view.hitTest(point) === screen.input)
        let actions = try XCTUnwrap(screen.input.menu(for: event)).items.compactMap(\.action)
        for action in [#selector(NSText.cut(_:)), #selector(NSText.copy(_:)), #selector(NSText.paste(_:))] { XCTAssertTrue(actions.contains(action), action.description) }
    }

    func testDisablingSearchEndsEditingAndPreservesTheQueryUntilReenabled() throws {
        let screen = try make()
        screen.set("locked", .bool(true))
        screen.click(magnifier)
        XCTAssertEqual(screen.field.state, .none)
        let field = try XCTUnwrap(screen.spoken)
        XCTAssertFalse(field.isAccessibilityEnabled())
        _ = field.accessibilityPerformPress()
        field.setAccessibilityValue("ignored")
        XCTAssertEqual(screen.value("q"), .string(""))
        XCTAssertFalse(screen.responds)

        screen.set("locked", .bool(false))
        screen.click(magnifier)
        XCTAssertTrue(screen.responds)
        screen.type("bridge")
        screen.set("locked", .bool(true))
        XCTAssertFalse(screen.responds)
        XCTAssertFalse(screen.input.isEditable)
        for x in [magnifier, cross] { screen.click(x) }
        XCTAssertFalse(screen.responds)
        XCTAssertEqual([screen.field.query, screen.value("q")?.asString], ["bridge", "bridge"])

        screen.set("locked", .bool(false))
        screen.click(magnifier)
        XCTAssertTrue(screen.input.isEditable)
        XCTAssertTrue(screen.responds)
    }

    func testDisablingSearchFinishesCompositionWithAMatchingBinding() throws {
        let screen = try focused(), input = screen.input
        screen.type("a")
        screen.mark("k")
        XCTAssertTrue(input.hasMarkedText())
        screen.set("locked", .bool(true))
        XCTAssertFalse(input.hasMarkedText())
        XCTAssertTrue(input.string.hasPrefix("a"))
        XCTAssertEqual(screen.value("q"), .string(input.string))
    }

    func testDisablingSearchCancelsAPressEvenIfReenabledBeforeRelease() throws {
        let screen = try make()
        screen.send(.leftMouseDown, 150)
        for locked in [true, false] { screen.set("locked", .bool(locked)) }
        screen.send(.leftMouseUp, 150)
        XCTAssertEqual(screen.field.state, .none)
        XCTAssertFalse(screen.responds)
    }

    func testRemovingAFieldTakesTheTextViewAwayAndClosesTheEmptySearch() throws {
        let screen = try focused()
        XCTAssertTrue(screen.responds)
        screen.set("shown", .bool(false))
        XCTAssertNil(screen.input.superview)
        XCTAssertFalse(screen.responds)
        XCTAssertEqual(screen.view.lineFieldControls, 0)
        screen.set("shown", .bool(true))
        XCTAssertEqual(screen.view.searchField(for: try XCTUnwrap(screen.view.element(id: "q")))?.state, State.none)
    }

    private typealias State = LoomLineFieldControl.State

    func testTabLeavesSearchAndTokenFieldsInDocumentOrder() throws {
        let screen = try make("""
        state q = ""
        state names = ""
        VStack {
            Button("Before") { }.id("before")
            SearchField("Search", text: $q).id("search")
            TokenField("Add", text: $names, tokens: []).id("tokens")
            Button("After") { }.id("after")
        }
        """, id: "search")
        let (window, view) = (screen.window, screen.view)
        func press(_ selector: Selector, typing text: String = "") throws {
            let editor = try XCTUnwrap(window.firstResponder as? NSTextView)
            if !text.isEmpty { editor.insertText(text, replacementRange: editor.selectedRange()) }
            editor.doCommand(by: selector)
            view.updateNow()
        }
        XCTAssertTrue(view.focusField(id: "search"))
        try press(#selector(NSResponder.insertTab(_:)), typing: "a")
        XCTAssertEqual(view.searchField(for: try XCTUnwrap(view.element(id: "search")))?.query, "a")
        XCTAssertEqual(view.focusedInputElement?.style.id, "tokens")
        try press(#selector(NSResponder.insertTab(_:)), typing: "b")
        XCTAssertEqual(view.runtime.value(of: "names"), .string("b"))
        XCTAssertEqual(view.focused?.style.id, "after")
        XCTAssertTrue(view.focusField(id: "tokens"))
        try press(#selector(NSResponder.insertBacktab(_:)))
        XCTAssertEqual(view.focusedInputElement?.style.id, "search")
        try press(#selector(NSResponder.insertBacktab(_:)))
        XCTAssertEqual(view.focused?.style.id, "before")
    }
}
