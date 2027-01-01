import AppKit
import LoomCore
import LoomUI
import XCTest

extension NSMenu {
    func submenuItem(containing action: String) -> NSMenuItem? {
        items.first { item in item.submenu?.items.contains { $0.action == NSSelectorFromString(action) } == true }
    }
}

final class TextKitEditorMenuTests: XCTestCase {
    private let font = NSFont.systemFont(ofSize: 13)

    private func makeEditor() -> (editor: LoomTextKitEditor, view: LoomMacPageView, window: NSWindow) {
        let made = textKitEditor(CGSize(width: 300, height: 100), font: font)
        made.editor.setAttributedText(NSAttributedString(string: "hello world here", attributes: [.font: font]))
        return made
    }

    private func rightClick(_ view: NSView, _ window: NSWindow, at point: CGPoint = CGPoint(x: 4, y: 8)) throws -> NSEvent {
        try XCTUnwrap(NSEvent.mouseEvent(with: .rightMouseDown, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0,
                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
    }

    private func actions(_ menu: NSMenu?) -> [String] {
        (menu?.items ?? []).map { $0.isSeparatorItem ? "-" : $0.action.map(NSStringFromSelector) ?? "submenu" }
    }

    func testTheStockMenuMatchesThePlainTextViewMenu() throws {
        let (editor, view, window) = makeEditor()
        editor.select(NSRange(location: 0, length: 5))
        let reference = NSTextView(frame: view.frame)
        reference.isRichText = false
        reference.string = editor.string
        reference.setSelectedRange(NSRange(location: 0, length: 5))
        window.contentView?.addSubview(reference)
        let stock = try XCTUnwrap(view.menu(for: try rightClick(view, window)))
        let native = try XCTUnwrap(reference.menu(for: try rightClick(reference, window)))

        let clipboard = ["cut:", "copy:", "paste:", "pasteAsPlainText:"]
        XCTAssertEqual(actions(stock).filter(clipboard.contains), clipboard)
        XCTAssertEqual(actions(native).filter(clipboard.contains), clipboard)
        for action in clipboard {
            XCTAssertEqual(stock.items.first { $0.action == NSSelectorFromString(action) }?.title,
                           native.items.first { $0.action == NSSelectorFromString(action) }?.title)
        }
        for anchor in ["showGuessPanel:", "replaceQuotesInSelection:", "uppercaseWord:", "startSpeaking:"] {
            let ours = try XCTUnwrap(stock.submenuItem(containing: anchor), anchor)
            let theirs = try XCTUnwrap(native.submenuItem(containing: anchor), anchor)
            XCTAssertEqual(ours.title, theirs.title)
            XCTAssertEqual(actions(ours.submenu), actions(theirs.submenu).filter { $0 != "addLinksInSelection:" }, anchor)
            for item in ours.submenu?.items ?? [] where !item.isSeparatorItem {
                XCTAssertEqual(item.title, theirs.submenu?.items.first { $0.action == item.action }?.title)
            }
        }
        let order = ["showGuessPanel:", "replaceQuotesInSelection:", "uppercaseWord:", "startSpeaking:"].compactMap { anchor in
            stock.submenuItem(containing: anchor).flatMap { stock.items.firstIndex(of: $0) }
        }
        XCTAssertEqual(order, order.sorted())
        XCTAssertTrue(stock.items.contains { $0.action == NSSelectorFromString("lookUpInDictionary:") && $0.title.contains("hello") })
    }

    func testTheHostRearrangesTheStockMenu() throws {
        let (editor, view, window) = makeEditor()
        var received: [String] = []
        editor.menuConfigurator = { menu in
            received = menu.items.compactMap { $0.action.map(NSStringFromSelector) }
            if let item = menu.submenuItem(containing: "orderFrontSubstitutionsPanel:") { menu.removeItem(item) }
            menu.addItem(NSMenuItem(title: "Settings", action: nil, keyEquivalent: ""))
            return menu
        }
        let menu = try XCTUnwrap(view.menu(for: try rightClick(view, window)))
        XCTAssertTrue(received.contains("paste:"))
        XCTAssertNil(menu.submenuItem(containing: "orderFrontSubstitutionsPanel:"))
        XCTAssertEqual(menu.items.last?.title, "Settings")
        editor.menuConfigurator = { _ in nil }
        XCTAssertNil(view.menu(for: try rightClick(view, window)))
        editor.menuProvider = { _ in NSMenu(title: "custom") }
        XCTAssertEqual(view.menu(for: try rightClick(view, window))?.title, "custom")
    }

    func testCaseTransformationsActOnTheSelectionOrTheWordAtTheCaret() {
        let (editor, view, _) = makeEditor()
        editor.select(NSRange(location: 0, length: 5))
        view.tryToPerform(NSSelectorFromString("uppercaseWord:"), with: nil)
        XCTAssertEqual(editor.string, "HELLO world here")
        XCTAssertEqual(editor.selection, NSRange(location: 0, length: 5))
        editor.select(NSRange(location: 8, length: 0))
        view.tryToPerform(NSSelectorFromString("capitalizeWord:"), with: nil)
        XCTAssertEqual(editor.string, "HELLO World here")
        view.tryToPerform(NSSelectorFromString("lowercaseWord:"), with: nil)
        XCTAssertEqual(editor.string, "HELLO world here")
        editor.undoManager?.undo()
        XCTAssertEqual(editor.string, "HELLO World here")
        editor.undoManager?.undo()
        XCTAssertEqual(editor.string, "HELLO world here")
    }

    func testCaseTransformationsKeepFormattingWhenTheLengthChanges() {
        let (editor, view, _) = makeEditor()
        let mark = NSAttributedString.Key("mark")
        let text = NSMutableAttributedString(string: "straße bold end", attributes: [.font: font])
        text.addAttribute(mark, value: "bold", range: NSRange(location: 7, length: 4))
        editor.setAttributedText(text)
        editor.select(NSRange(location: 0, length: text.length))
        view.tryToPerform(NSSelectorFromString("uppercaseWord:"), with: nil)
        XCTAssertEqual(editor.string, "STRASSE BOLD END")
        var marked = NSRange()
        XCTAssertNil(editor.textStorage.attribute(mark, at: 0, effectiveRange: nil))
        XCTAssertEqual(editor.textStorage.attribute(mark, at: 8, longestEffectiveRange: &marked, in: NSRange(location: 0, length: editor.textStorage.length)) as? String, "bold")
        XCTAssertEqual(marked, NSRange(location: 8, length: 4))
    }

    func testReplaceInSelectionAppliesTheCheckerResultsAsOneStep() {
        let (editor, view, _) = makeEditor()
        editor.setAttributedText(NSAttributedString(string: "a -- b -- c", attributes: [.font: font]))
        editor.textChecker = { text, range, types, _ in
            guard types & NSTextCheckingResult.CheckingType.dash.rawValue != 0 else { return [] }
            var results: [NSTextCheckingResult] = []
            var search = range
            let string = text as NSString
            while true {
                let found = string.range(of: "--", options: [], range: search)
                guard found.location != NSNotFound else { break }
                results.append(.dashCheckingResult(range: found, replacementString: "\u{2014}"))
                search = NSRange(location: NSMaxRange(found), length: NSMaxRange(range) - NSMaxRange(found))
            }
            return results
        }
        editor.select(NSRange(location: 0, length: 6))
        view.tryToPerform(NSSelectorFromString("replaceDashesInSelection:"), with: nil)
        XCTAssertEqual(editor.string, "a \u{2014} b -- c")
        editor.select(NSRange(location: 10, length: 0))
        view.tryToPerform(NSSelectorFromString("replaceDashesInSelection:"), with: nil)
        XCTAssertEqual(editor.string, "a \u{2014} b \u{2014} c")
        XCTAssertEqual(editor.selection, NSRange(location: 9, length: 0))
        editor.undoManager?.undo()
        XCTAssertEqual(editor.string, "a \u{2014} b -- c")
    }

    func testTogglesValidationAndServicesFollowTheTextView() throws {
        let (editor, view, _) = makeEditor()
        let reference = NSTextView(frame: .zero)
        XCTAssertEqual(editor.smartInsertDeleteEnabled, reference.smartInsertDeleteEnabled)
        XCTAssertEqual(editor.isAutomaticLinkDetectionEnabled, reference.isAutomaticLinkDetectionEnabled)
        XCTAssertEqual(editor.isAutomaticDataDetectionEnabled, reference.isAutomaticDataDetectionEnabled)
        var saves = 0
        editor.onTextCheckingSettingsChange = { saves += 1 }
        for action in ["toggleSmartInsertDelete:", "toggleAutomaticLinkDetection:", "toggleAutomaticDataDetection:"] {
            let item = NSMenuItem(title: "", action: NSSelectorFromString(action), keyEquivalent: "")
            XCTAssertTrue(view.responds(to: item.action))
            XCTAssertTrue(view.validateUserInterfaceItem(item))
            let before = item.state
            view.tryToPerform(NSSelectorFromString(action), with: nil)
            XCTAssertTrue(view.validateUserInterfaceItem(item))
            XCTAssertNotEqual(item.state, before, action)
        }
        XCTAssertEqual(saves, 3)

        let start = NSMenuItem(title: "", action: NSSelectorFromString("startSpeaking:"), keyEquivalent: "")
        let stop = NSMenuItem(title: "", action: NSSelectorFromString("stopSpeaking:"), keyEquivalent: "")
        XCTAssertTrue(view.validateUserInterfaceItem(start))
        XCTAssertFalse(view.validateUserInterfaceItem(stop))
        editor.isEditable = false
        XCTAssertFalse(view.validateUserInterfaceItem(NSMenuItem(title: "", action: NSSelectorFromString("uppercaseWord:"), keyEquivalent: "")))
        editor.isEditable = true

        editor.select(NSRange(location: 0, length: 5))
        XCTAssertNotNil(view.validRequestor(forSendType: .string, returnType: nil))
        editor.acceptsTextServices = false
        XCTAssertNil(view.validRequestor(forSendType: .string, returnType: nil))
    }
}
