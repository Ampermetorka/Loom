import AppKit
import LoomCore
import LoomUI
import XCTest

final class TextKitEditorBridgeTests: XCTestCase {
    private func makeEditor() -> (editor: LoomTextKitEditor, view: LoomMacPageView, window: NSWindow) { textKitEditor(CGSize(width: 300, height: 120)) }

    func testEditMenuActionsReachTheEditorThroughTheResponderChain() throws {
        let (editor, view, _) = makeEditor()
        let pasteboard = NSPasteboard(name: NSPasteboard.Name("loom.textkit.bridge.\(UUID().uuidString)"))
        defer { pasteboard.releaseGlobally() }
        editor.pasteboard = pasteboard
        editor.allowsRichPaste = true
        editor.setAttributedText(NSAttributedString(string: "hello world", attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        let delete = NSSelectorFromString("delete:")
        let plain = NSSelectorFromString("pasteAsPlainText:")
        XCTAssertTrue(view.responds(to: delete))
        XCTAssertTrue(view.responds(to: plain))
        let deleteItem = NSMenuItem(title: "", action: delete, keyEquivalent: "")
        XCTAssertFalse(view.validateUserInterfaceItem(deleteItem))
        editor.select(NSRange(location: 5, length: 6))
        XCTAssertTrue(view.validateUserInterfaceItem(deleteItem))
        view.perform(delete, with: nil)
        XCTAssertEqual(editor.string, "hello")

        pasteboard.clearContents()
        pasteboard.writeObjects([NSAttributedString(string: " big", attributes: [.font: NSFont.boldSystemFont(ofSize: 30)])])
        view.perform(plain, with: nil)
        XCTAssertEqual(editor.string, "hello big")
        XCTAssertEqual(editor.textStorage.attribute(.font, at: 7, effectiveRange: nil) as? NSFont, NSFont.systemFont(ofSize: 15))
    }

    func testSpellingTogglesValidateWithStateAndToggleThroughTheView() {
        let (editor, view, _) = makeEditor()
        let toggle = NSSelectorFromString("toggleContinuousSpellChecking:")
        XCTAssertTrue(view.responds(to: toggle))
        let item = NSMenuItem(title: "", action: toggle, keyEquivalent: "")
        XCTAssertTrue(view.validateUserInterfaceItem(item))
        XCTAssertEqual(item.state, .off)
        view.perform(toggle, with: item)
        XCTAssertTrue(editor.isContinuousSpellCheckingEnabled)
        XCTAssertTrue(view.validateUserInterfaceItem(item))
        XCTAssertEqual(item.state, .on)
        for name in ["toggleGrammarChecking:", "toggleAutomaticSpellingCorrection:", "toggleAutomaticQuoteSubstitution:",
                     "toggleAutomaticDashSubstitution:", "toggleAutomaticTextReplacement:", "checkSpelling:", "showGuessPanel:"] {
            XCTAssertTrue(view.responds(to: NSSelectorFromString(name)), name)
        }
    }

    func testDetachedViewDoesNotClaimEditorActions() {
        let (editor, view, _) = makeEditor()
        editor.detach()
        XCTAssertFalse(view.responds(to: NSSelectorFromString("toggleContinuousSpellChecking:")))
        for name in ["delete:", "paste:", "cut:", "undo:"] {
            XCTAssertFalse(view.validateUserInterfaceItem(NSMenuItem(title: "", action: NSSelectorFromString(name), keyEquivalent: "")), name)
        }
    }

    func testOtherDocumentInputsOnlyClaimTheActionsTheyAnswer() {
        let view = editorPage(.zero)
        let input = MinimalInput()
        view.documentTextInput = input
        XCTAssertTrue(view.responds(to: NSSelectorFromString("paste:")))
        for name in ["delete:", "pasteAsPlainText:", "toggleContinuousSpellChecking:", "checkSpelling:", "changeSpelling:"] {
            XCTAssertFalse(view.responds(to: NSSelectorFromString(name)), name)
        }
        XCTAssertNil(view.validRequestor(forSendType: .string, returnType: nil) as? LoomMacPageView)
        withExtendedLifetime(input) {}
    }

    func testChangeSpellingIgnoresSendersWithoutASelectedCell() {
        let (editor, view, _) = makeEditor()
        editor.setAttributedText(NSAttributedString(string: "qwzx"))
        editor.select(NSRange(location: 0, length: 4))
        view.perform(NSSelectorFromString("changeSpelling:"), with: NSMenuItem(title: "x", action: nil, keyEquivalent: ""))
        XCTAssertEqual(editor.string, "qwzx")
    }
}

private final class MinimalInput: LoomDocumentTextInput {
    var selection = NSRange(location: 0, length: 0)
    var markedRange = NSRange(location: NSNotFound, length: 0)
    var undoManager: UndoManager? { nil }
    var accessibility: LoomEditorAccessibility {
        LoomEditorAccessibility(label: nil, placeholder: nil, value: "", selection: selection, selectedText: "", lines: [])
    }
    func insert(_ text: String, replacing range: NSRange) {}
    func mark(_ text: String, selecting selection: NSRange, replacing range: NSRange) {}
    func unmark() {}
    func substring(in proposedRange: NSRange) -> (text: NSAttributedString, range: NSRange)? { nil }
    func rect(for proposedRange: NSRange) -> (rect: NSRect, range: NSRange)? { nil }
    func index(at point: NSPoint) -> Int { 0 }
    func accessibilitySelect(_ range: NSRange) {}
    func accessibilityRange(at point: NSPoint) -> NSRange { NSRange(location: 0, length: 0) }
    func accessibilityRect(for range: NSRange) -> NSRect { .zero }
    func allowsCommand(_ action: Selector) -> Bool? { NSStringFromSelector(action) == "paste:" ? true : nil }
    func performCommand(_ action: Selector, sender: Any?) -> Bool { false }
}
