import AppKit
@testable import LoomTools
@testable import LoomUI
import XCTest

final class CodeEditorPageTests: XCTestCase {
    private var window: NSWindow!
    private var editor: LoomCodeEditorView!
    private var host: LoomMacPageView!

    override func setUpWithError() throws {
        _ = NSApplication.shared
        window = makeWindow(frame: NSRect(x: 0, y: 0, width: 720, height: 480))
        editor = LoomCodeEditorView(frame: NSRect(x: 0, y: 0, width: 720, height: 480))
        window.contentView = editor
        host = try XCTUnwrap(editor.page.platformView as? LoomMacPageView)
    }

    override func tearDown() { window.close() }

    private func open(_ text: String, at offset: Int) {
        editor.setText(text, language: .plain)
        editor.focus()
        (0..<offset).forEach { _ in host.doCommand(by: #selector(NSResponder.moveRight(_:))) }
    }

    private func press(_ letter: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags) -> Bool {
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: letter, charactersIgnoringModifiers: letter, isARepeat: false, keyCode: code)
        return event.map(window.contentView!.performKeyEquivalent) ?? false
    }

    func testDraftsOfAnInputMethodStandInTheLineAndAreUndoneAtOnce() {
        open("let a = 1", at: 4)
        XCTAssertTrue(window.firstResponder === host)
        let none = NSRange(location: NSNotFound, length: 0)
        host.setMarkedText("にほ", selectedRange: NSRange(location: 2, length: 0), replacementRange: none)
        XCTAssertEqual(host.markedRange(), NSRange(location: 4, length: 2))
        XCTAssertEqual(host.selectedRange(), NSRange(location: 6, length: 0))
        host.setMarkedText("日本", selectedRange: NSRange(location: 0, length: 2), replacementRange: none)
        XCTAssertEqual(host.attributedSubstring(forProposedRange: NSRange(location: 4, length: 2), actualRange: nil)?.string, "日本")
        host.insertText("日本", replacementRange: none)
        XCTAssertFalse(host.hasMarkedText())
        XCTAssertEqual(editor.text, "let 日本a = 1")
        XCTAssertTrue(press("z", 6, .command))
        XCTAssertEqual(editor.text, "let a = 1")
        host.insertText("é", replacementRange: NSRange(location: 4, length: 1))
        XCTAssertEqual(editor.text, "let é = 1")
    }

    func testTheCandidateWindowStandsAtTheCaret() {
        open("a\nbc", at: 3)
        let caret = host.firstRect(forCharacterRange: NSRange(location: 3, length: 0), actualRange: nil)
        let corner = window.convertToScreen(editor.convert(editor.bounds, to: nil))
        XCTAssertEqual(caret.minX - corner.minX, 46 + LoomCodeEditorView.advance, accuracy: 0.5)
        XCTAssertEqual(corner.maxY - caret.maxY, 27, accuracy: 0.5)
    }

    func testTheEditMenuUndoesAndRedoes() {
        open("a", at: 1)
        let undo = NSMenuItem(title: "", action: Selector(("undo:")), keyEquivalent: "")
        XCTAssertFalse(host.validateUserInterfaceItem(undo))
        host.insertText("b", replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertTrue(host.validateUserInterfaceItem(undo))
        NSApp.sendAction(Selector(("undo:")), to: host, from: nil)
        XCTAssertEqual(editor.text, "a")
        NSApp.sendAction(Selector(("redo:")), to: host, from: nil)
        XCTAssertEqual(editor.text, "ab")
    }

    func testShortcutsAndKeysReachThePage() {
        open("ab\nc", at: 0)
        var saves = 0
        editor.onSave = { saves += 1 }
        XCTAssertTrue(press("s", 1, .command))
        XCTAssertEqual(saves, 1)
        XCTAssertFalse(press("k", 40, .command))
        host.doCommand(by: #selector(NSResponder.moveToEndOfLine(_:)))
        host.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        XCTAssertEqual(editor.text, "ab\n\nc")
        let tab = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48)
        tab.map(host.keyDown)
        XCTAssertEqual(editor.text, "ab\n    \nc")
    }

    private func event(_ kind: NSEvent.EventType, _ character: Double, _ line: Double) throws -> NSEvent {
        let place = host.convert(NSPoint(x: 46 + character * LoomCodeEditorView.advance, y: 8 + (line - 0.5) * 19), to: nil)
        return try XCTUnwrap(NSEvent.mouseEvent(with: kind, location: place, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
    }

    private func mouse(_ kind: NSEvent.EventType, _ character: Double, _ line: Double) throws {
        let event = try event(kind, character, line)
        switch kind {
        case .leftMouseDown: host.mouseDown(with: event)
        case .leftMouseDragged: host.mouseDragged(with: event)
        default: host.mouseUp(with: event)
        }
        host.updateNow()
    }

    func testADragSelectsInBothDirections() throws {
        open("one two\nthree four", at: 0)
        try mouse(.leftMouseDown, 4, 1)
        try mouse(.leftMouseDragged, 5, 2)
        XCTAssertEqual(host.selectedRange(), NSRange(location: 4, length: 9))
        host.beginTextDrag = { _, _ in XCTFail("a selection that leaves the editor is not a drag") }
        try mouse(.leftMouseDragged, 5, 40)
        try mouse(.leftMouseDragged, 1, 1)
        try mouse(.leftMouseUp, 1, 1)
        XCTAssertEqual(host.selectedRange(), NSRange(location: 1, length: 3))
        try mouse(.leftMouseDragged, 5, 2)
        XCTAssertEqual(try commands(5, 2), ["cut:", "copy:", "paste:", "selectAll:"])
    }

    private func commands(_ character: Double, _ line: Double) throws -> [String]? {
        host.menu(for: try event(.rightMouseDown, character, line))?.items.compactMap(\.action).map(NSStringFromSelector)
    }

    func testTheMenuOpensAnywhereInTheEditor() throws {
        open("one two\nthree four", at: 0)
        for (character, line) in [(0.5, 1.0), (5, 2), (20, 1), (2, 5)] {
            XCTAssertEqual(try commands(character, line), ["paste:", "selectAll:"], "\(character) \(line)")
        }
    }

    func testVoiceOverReadsOneFocusedTextArea() throws {
        open("one\ntwo", at: 2)
        host.updateNow()
        let children = try XCTUnwrap(host.accessibilityChildren() as? [LoomAccessibilityElement])
        XCTAssertEqual(children.map { $0.accessibilityRole() }, [.textArea])
        XCTAssertEqual(children.first?.accessibilityLabel(), "Loom code editor")
        XCTAssertEqual(children.first?.accessibilityValue() as? String, "one\ntwo")
        XCTAssertTrue(host.accessibilityFocusedUIElement as? LoomAccessibilityElement === children.first)
        host.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
        host.doCommand(by: #selector(NSResponder.moveLeftAndModifySelection(_:)))
        let area = try XCTUnwrap(host.accessibilityFocusedUIElement as? LoomAccessibilityElement)
        XCTAssertEqual(area.accessibilityNumberOfCharacters(), 7)
        XCTAssertEqual(area.accessibilitySelectedTextRange(), NSRange(location: 0, length: 2))
        XCTAssertEqual(area.accessibilitySelectedText(), "on")
        XCTAssertEqual(area.accessibilityLine(for: 5), 1)
        XCTAssertEqual(area.accessibilityVisibleCharacterRange(), NSRange(location: 0, length: 7))
        XCTAssertEqual(area.accessibilityRange(forLine: 1), NSRange(location: 4, length: 3))
    }

    func testKeysThatAPersonMayBindMoveAndDelete() throws {
        open("one two\nthree", at: 0)
        for (selector, range) in [("moveWordRight:", 3), ("moveDown:", 11), ("moveUp:", 3), ("moveToEndOfParagraph:", 7)] {
            host.doCommand(by: NSSelectorFromString(selector))
            host.updateNow()
            XCTAssertEqual(host.selectedRange(), NSRange(location: range, length: 0), selector)
        }
        host.doCommand(by: #selector(NSResponder.deleteWordBackward(_:)))
        XCTAssertEqual(editor.text, "one \nthree")
    }

    private func key(_ letter: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags, plain: String? = nil) throws {
        let event = try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: letter,
                                                   charactersIgnoringModifiers: plain ?? letter, isARepeat: false, keyCode: code))
        if !flags.contains(.command) || !window.contentView!.performKeyEquivalent(with: event) { host.keyDown(with: event) }
        host.updateNow()
    }

    private func click(_ id: String) throws {
        host.updateNow()
        var spots: [CGPoint] = []
        for y in stride(from: 4.0, to: 480, by: 8) { for x in stride(from: 4.0, to: 720, by: 8) where host.interactiveRegion(at: CGPoint(x: x, y: y))?.id == id { spots.append(CGPoint(x: x, y: y)) } }
        let place = host.convert(try XCTUnwrap(spots.isEmpty ? nil : spots[spots.count / 2], id), to: nil)
        for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = try XCTUnwrap(NSEvent.mouseEvent(with: kind, location: place, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
            kind == .leftMouseDown ? host.mouseDown(with: event) : host.mouseUp(with: event)
            host.updateNow()
        }
    }

    func testAClickOnTheListAcceptsItsRow() throws {
        editor.setText("", language: .loom)
        editor.focus()
        try key("V", 9, [])
        XCTAssertGreaterThan(editor.page.value(of: "completions")?.asList?.count ?? 0, 2)
        try click("completion.2")
        XCTAssertEqual(editor.page.value(of: "completions"), .list([]))
        XCTAssertGreaterThan(editor.text.count, 1, editor.text)
    }

    func testTheSearchBarTakesClicksAndKeys() throws {
        open("one two one two one", at: 0)
        let found = { self.editor.page.value(of: "found")?.asString }
        try key("f", 3, .command)
        host.insertText("one", replacementRange: NSRange(location: NSNotFound, length: 0))
        host.updateNow()
        XCTAssertEqual(found(), "1 of 3")
        for (letter, code) in [("q", 12), ("\u{7f}", 51), ("\u{f702}", 123), ("\u{7f}", 51), ("n", 45)] as [(String, UInt16)] { try key(letter, code, []) }
        XCTAssertEqual(editor.page.value(of: "query"), .string("one"))
        XCTAssertEqual(found(), "1 of 3")
        try click("find.next")
        XCTAssertEqual(found(), "2 of 3")
        try click("find.previous")
        XCTAssertEqual(found(), "1 of 3")
        try key("g", 5, .command)
        XCTAssertEqual(found(), "2 of 3")
        try key("g", 5, [.command, .shift])
        XCTAssertEqual(found(), "1 of 3")
        try key("\u{1b}", 53, [])
        XCTAssertEqual(editor.page.value(of: "finding"), .bool(false))
        try key("f", 3, .command)
        try click("find.close")
        XCTAssertEqual(editor.page.value(of: "finding"), .bool(false))
    }

    func testControlKeysMoveAndDeleteAsInEveryMacField() throws {
        open("one two\nthree", at: 0)
        for (letter, code, control, place) in [("e", 14, "\u{5}", 7), ("a", 0, "\u{1}", 0), ("f", 3, "\u{6}", 1), ("n", 45, "\u{e}", 9), ("p", 35, "\u{10}", 1), ("b", 11, "\u{2}", 0)] as [(String, UInt16, String, Int)] {
            try key(control, code, .control, plain: letter)
            XCTAssertEqual(host.selectedRange(), NSRange(location: place, length: 0), letter)
        }
        try key("\u{4}", 2, .control, plain: "d")
        XCTAssertEqual(editor.text, "ne two\nthree")
        try key("\u{b}", 40, .control, plain: "k")
        XCTAssertEqual(editor.text, "\nthree")
    }

    func testLettersOfShortcutsAreTypedAsText() throws {
        open("", at: 0)
        for (letter, code) in [("x", 7), ("c", 8), ("z", 6), ("v", 9), ("a", 0), ("b", 11)] as [(String, UInt16)] {
            host.keyDown(with: try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: letter, charactersIgnoringModifiers: letter, isARepeat: false, keyCode: code)))
        }
        XCTAssertEqual(editor.text, "xczvab")
    }

    func testACommandClickSelectsTheDeclaration() throws {
        editor.setText("state title = 1\nVStack { Text(title) }", language: .loom)
        editor.focus()
        func click(_ character: Double, _ flags: NSEvent.ModifierFlags) throws {
            let point = editor.convert(NSPoint(x: 46 + (character + 0.5) * LoomCodeEditorView.advance, y: 37), from: host)
            let place = editor.convert(point, to: nil)
            for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let event = try XCTUnwrap(NSEvent.mouseEvent(with: kind, location: place, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
                kind == .leftMouseDown ? host.mouseDown(with: event) : host.mouseUp(with: event)
            }
            host.updateNow()
        }
        try click(15, [])
        XCTAssertEqual(host.selectedRange().length, 0)
        try click(15, .command)
        XCTAssertEqual(host.selectedRange(), NSRange(location: 6, length: 5))
    }

    func testTheUnderlineOfANameGoesWithTheCommandKey() throws {
        editor.setText("state title = 1\nVStack { Text(title) }", language: .loom)
        editor.focus()
        func press(_ flags: NSEvent.ModifierFlags) throws {
            host.flagsChanged(with: try XCTUnwrap(NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 55)))
        }
        let place = host.convert(CGPoint(x: 46 + 15.5 * LoomCodeEditorView.advance, y: 37), to: nil)
        host.mouseMoved(with: try XCTUnwrap(NSEvent.mouseEvent(with: .mouseMoved, location: place, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0)))
        try press(.command)
        XCTAssertEqual(editor.page.value(of: "linked"), .bool(true))
        host.updateNow()
        XCTAssertTrue(NSCursor.current === NSCursor.pointingHand)
        try press([])
        host.updateNow()
        XCTAssertEqual(editor.page.value(of: "linked"), .bool(false))
        XCTAssertTrue(NSCursor.current === NSCursor.iBeam)
    }

    func testALetterInALongFileIsQuick() {
        editor.setText((0..<10_000).map { "    \"key\($0)\": [\($0), true]," }.joined(separator: "\n"), language: .json)
        editor.focus()
        let start = Date()
        for letter in "abcdefghij" {
            host.insertText(String(letter), replacementRange: NSRange(location: NSNotFound, length: 0))
            host.updateNow()
        }
        let time = Date().timeIntervalSince(start) / 10
        print("LETTER \(time * 1000) ms")
        XCTAssertTrue(editor.text.hasPrefix("abcdefghij"))
        XCTAssertLessThan(time, 0.1)
    }
}
