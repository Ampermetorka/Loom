import AppKit
import XCTest
import LoomApp
import LoomCompiler
import LoomCore
@testable import LoomUI

final class MacPageServicesTests: XCTestCase {
    private var drags = 0
    private let pasteboard = NSPasteboard(name: NSPasteboard.Name("loom.test.page.services.\(UUID().uuidString)"))
    private let field = "TextField(\"Name\", text: $name).id(\"name\").lineLimit(3).frame(width: 240, height: 80)"

    override func tearDown() {
        pasteboard.releaseGlobally()
    }

    private func show(_ fields: String, private secret: String? = nil, _ body: (LoomApplicationPage, LoomMacPageView, NSWindow) throws -> Void) throws {
        try showDirectPage(fields, private: secret, prepare: { [unowned self] in $0.beginTextDrag = { [unowned self] _, _ in drags += 1 } }, body)
    }

    private func place(of index: Int, in host: LoomMacPageView, _ window: NSWindow) -> CGPoint {
        let rect = window.convertFromScreen(host.firstRect(forCharacterRange: NSRange(location: index, length: 1), actualRange: nil))
        return CGPoint(x: rect.minX + 1, y: rect.midY)
    }

    private func mouse(_ kind: NSEvent.EventType, _ point: CGPoint, _ window: NSWindow, clicks: Int = 1) throws -> NSEvent {
        try XCTUnwrap(NSEvent.mouseEvent(with: kind, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }

    private func selectTheLastWord(_ host: LoomMacPageView, _ window: NSWindow) throws {
        XCTAssertTrue(host.focusField(id: "name", selectAll: false))
        host.insertText("alpha beta", replacementRange: NSRange(location: NSNotFound, length: 0))
        host.updateNow()
        let word = place(of: 7, in: host, window)
        host.mouseDown(with: try mouse(.leftMouseDown, word, window, clicks: 2))
        host.mouseUp(with: try mouse(.leftMouseUp, word, window, clicks: 2))
        host.updateNow()
        XCTAssertEqual(host.selectedRange(), NSRange(location: 6, length: 4))
    }

    private func dragTheSelectionOut(_ host: LoomMacPageView, _ window: NSWindow, from: CGPoint? = nil) throws {
        host.mouseDown(with: try mouse(.leftMouseDown, from ?? place(of: 7, in: host, window), window))
        host.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: -40, y: -40), window))
        host.updateNow()
    }

    private func selectAPrivateText(_ host: LoomMacPageView) {
        XCTAssertTrue(host.focusField(id: "name", selectAll: false))
        host.insertText("alpha beta", replacementRange: NSRange(location: NSNotFound, length: 0))
        XCTAssertTrue(host.focusField(id: "name", selectAll: true))
        host.updateNow()
        XCTAssertEqual(host.selectedRange(), NSRange(location: 0, length: 10))
    }

    private func dropBack(at index: Int, mask: NSDragOperation, _ host: LoomMacPageView, _ window: NSWindow) {
        let info = ShieldDraggingInfo(files: [], location: place(of: index, in: host, window), window: window)
        (info.draggingSource, info.draggingSourceOperationMask) = (host, mask)
        XCTAssertNotEqual(host.draggingUpdated(info), [])
        XCTAssertTrue(host.performDragOperation(info))
        host.endTextDrag(mask.contains(.move) ? .move : .copy)
        host.updateNow()
    }

    func testADragThatLeftThePageAndCameBackMovesOrCopiesAndNeverDoubles() throws {
        for (mask, result) in [(NSDragOperation([.copy, .move]), "betaalpha "), (.copy, "betaalpha beta")] {
            drags = 0
            try show(field) { app, host, window in
                try selectTheLastWord(host, window)
                try dragTheSelectionOut(host, window)
                XCTAssertEqual(drags, 1)
                dropBack(at: 0, mask: mask, host, window)
                XCTAssertEqual(app.value(of: "name"), .string(result))
            }
        }
        try show(field) { app, host, window in
            try selectTheLastWord(host, window)
            try dragTheSelectionOut(host, window)
            dropBack(at: 7, mask: [.copy, .move], host, window)
            XCTAssertEqual(app.value(of: "name"), .string("alpha beta"))
        }
    }

    func testACancelledDragAndADropInAnotherProgramKeepOrRemoveTheText() throws {
        for (operation, result) in [(NSDragOperation(), "alpha beta"), (.copy, "alpha beta"), (.move, "alpha "), (.delete, "alpha ")] {
            try show(field) { app, host, window in
                try selectTheLastWord(host, window)
                try dragTheSelectionOut(host, window)
                host.endTextDrag(operation)
                host.mouseUp(with: try mouse(.leftMouseUp, place(of: 0, in: host, window), window))
                host.updateNow()
                XCTAssertEqual(app.value(of: "name"), .string(result), "\(operation.rawValue)")
                if result != "alpha beta" {
                    host.undo(nil)
                    XCTAssertEqual(app.value(of: "name"), .string("alpha beta"))
                }
            }
        }
    }

    func testTheServicesMenuTakesTheSelectionAndPutsTextBackInOneStep() throws {
        try show(field) { app, host, window in
            try selectTheLastWord(host, window)
            XCTAssertTrue(host.validRequestor(forSendType: .string, returnType: .string) as AnyObject === host)
            XCTAssertTrue(host.writeSelection(to: pasteboard, types: [.string]))
            XCTAssertEqual(pasteboard.string(forType: .string), "beta")
            pasteboard.clearContents()
            pasteboard.setString("gamma", forType: .string)
            XCTAssertTrue(host.readSelection(from: pasteboard))
            XCTAssertEqual(app.value(of: "name"), .string("alpha gamma"))
            host.undo(nil)
            XCTAssertEqual(app.value(of: "name"), .string("alpha beta"))
        }
    }

    func testAPrivateFieldNeverGivesItsTextToServices() throws {
        for secret in [field + ".secure(true)", field + ".contentType(\"password\")"] {
            try show(field, private: secret) { _, host, window in
                selectAPrivateText(host)
                pasteboard.clearContents()
                XCTAssertNil(host.validRequestor(forSendType: .string, returnType: nil), secret)
                XCTAssertNil(host.validRequestor(forSendType: nil, returnType: .string), secret)
                XCTAssertFalse(host.writeSelection(to: pasteboard, types: [.string]), secret)
                XCTAssertNil(pasteboard.string(forType: .string), secret)
            }
        }
    }

    func testAPrivateFieldNeverGivesItsTextToADrag() throws {
        for content in ["password", "oneTimeCode"] {
            drags = 0
            try show(field, private: field + ".contentType(\"\(content)\")") { _, host, window in
                selectAPrivateText(host)
                try dragTheSelectionOut(host, window, from: place(of: 2, in: host, window))
                var reply = try XCTUnwrap(host.session.handle?.observe([.string("editing"), .string("drag")]))
                _ = (reply.integer(8), reply.count())
                XCTAssertEqual(reply.byte(), 1, content)
                XCTAssertEqual(drags, 0, content)
            }
        }
    }

    func testAPageWithoutAFocusedFieldOffersNothing() throws {
        for fields in [field, "Text(\"alpha beta\").frame(width: 240, height: 80)"] {
            try show(fields) { app, host, window in
                app.set(["name": "alpha beta"])
                host.updateNow()
                XCTAssertTrue(window.makeFirstResponder(host))
                host.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: -40, y: -40), window))
                XCTAssertNil(host.validRequestor(forSendType: .string, returnType: nil), fields)
                XCTAssertNil(host.validRequestor(forSendType: nil, returnType: .string), fields)
                XCTAssertFalse(host.writeSelection(to: pasteboard, types: [.string]), fields)
                XCTAssertEqual(drags, 0, fields)
            }
        }
    }

    private func showTexts(_ modifiers: String, _ body: (LoomMacPageView, NSWindow, _ copied: () -> NSAttributedString?, _ menus: () -> [LoomTextMenu]) throws -> Void) throws {
        var copied: NSAttributedString?, menus: [LoomTextMenu] = []
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.platform.directPage = "texts"
        context.copyAttributedText = { copied = $0; return true }
        context.copyText = { _ in XCTFail("a copy without its style"); return true }
        context.textMenu = { menus.append($1) }
        let document = try LoomCompiler.compile("""
            VStack(alignment: .leading, spacing: 0) {
                Text(spans: [["text": "alpha "], ["text": "beta", "weight": "bold"]])\(modifiers).id("one").frame(height: 30)
                Text(spans: [["text": "gamma "], ["text": "secret", "spoiler": true], ["text": " delta"]])\(modifiers).id("two").frame(height: 30)
                Spacer()
            }.fillWidth().fillHeight()
            """)
        let app = LoomApplicationPage(id: "texts", document: document, context: context, initialState: [:], frame: CGRect(x: 0, y: 0, width: 260, height: 100), trust: .app)
        let host = try XCTUnwrap(app.platformView as? LoomMacPageView)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { app.page?.close(); window.close() }
        host.beginTextDrag = { [unowned self] _, _ in drags += 1 }
        app.startSources()
        host.updateNow()
        XCTAssertTrue(window.makeFirstResponder(host))
        try body(host, window, { copied }, { menus })
    }

    private func dragOverTheTexts(_ host: LoomMacPageView, _ window: NSWindow) throws {
        let (first, last) = (try XCTUnwrap(host.pageRect(id: "one")), try XCTUnwrap(host.pageRect(id: "two")))
        let ends = [CGPoint(x: first.minX + 1, y: first.midY), CGPoint(x: last.maxX - 1, y: last.midY)].map { host.convert($0, to: nil) }
        host.mouseDown(with: try mouse(.leftMouseDown, ends[0], window))
        host.updateNow()
        host.mouseDragged(with: try mouse(.leftMouseDragged, ends[1], window))
        host.mouseUp(with: try mouse(.leftMouseUp, ends[1], window))
        host.updateNow()
    }

    private func arrow(_ name: NSEvent.ModifierFlags, _ code: UInt16, _ window: NSWindow) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [name, .numericPad, .function], timestamp: 1, windowNumber: window.windowNumber,
                                       context: nil, characters: "\u{F702}", charactersIgnoringModifiers: "\u{F702}", isARepeat: false, keyCode: code))
    }

    func testASelectionOverTwoTextsKeepsTheStyleAndLeavesOutAClosedSpoiler() throws {
        try showTexts(".selectable(\"page\")") { host, window, copied, menus in
            try dragOverTheTexts(host, window)
            XCTAssertTrue(host.tryToPerform(#selector(NSText.copy(_:)), with: nil))
            let text = try XCTUnwrap(copied())
            XCTAssertEqual(text.string, "alpha beta\ngamma  delta")
            let fonts = [0, 7].map { text.attribute(.font, at: $0, effectiveRange: nil) as? NSFont }
            XCTAssertNotEqual(fonts[0], fonts[1])
            host.keyDown(with: try arrow(.shift, 123, window))
            host.updateNow()
            XCTAssertTrue(host.tryToPerform(#selector(NSText.copy(_:)), with: nil))
            XCTAssertEqual(copied()?.string, "alpha beta\ngamma  delt")
            let place = host.convert(CGPoint(x: 8, y: try XCTUnwrap(host.pageRect(id: "one")).midY), to: nil)
            host.rightMouseDown(with: try mouse(.rightMouseDown, place, window))
            XCTAssertEqual(menus().map(\.text), ["alpha beta\ngamma  delt"])
            XCTAssertEqual(menus().first?.attributedText?.string, "alpha beta\ngamma  delt")
        }
    }

    func testALinkUnderThePointerIsNamedWithoutSelectingIt() throws {
        for way in ["page", "never"] {
            let linked = ".selectable(\"\(way)\").onLink {}.id(\"link\")\n                Text(spans: [[\"text\": \"here\", \"link\": \"target\"]]).selectable(\"\(way)\").onLink {}"
            try showTexts(linked) { host, window, copied, _ in
                let rect = try XCTUnwrap(host.pageRect(id: "one"))
                XCTAssertEqual(host.linkTarget(at: CGPoint(x: rect.minX + 4, y: rect.midY)), "target", way)
                XCTAssertNil(host.selectedPageText, way)
                XCTAssertFalse(host.validateUserInterfaceItem(NSMenuItem(title: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")), way)
            }
        }
    }

    func testAProtectedTextIsNotCopiedByAMenuAShortcutAServiceOrADrag() throws {
        for modifiers in [".selectable(false)", ".selectable(\"never\").onLink {}", ".selectable(\"page\").preventsCapture()"] {
            drags = 0
            try showTexts(modifiers) { host, window, copied, menus in
                try dragOverTheTexts(host, window)
                let copy = NSMenuItem(title: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
                XCTAssertFalse(host.validateUserInterfaceItem(copy), modifiers)
                host.copy(nil)
                host.keyDown(with: try arrow(.shift, 124, window))
                XCTAssertNil(host.selectedPageText, modifiers)
                let place = host.convert(CGPoint(x: 8, y: try XCTUnwrap(host.pageRect(id: "one")).midY), to: nil)
                host.rightMouseDown(with: try mouse(.rightMouseDown, place, window))
                XCTAssertEqual(menus().count, 0, modifiers)
                XCTAssertNil(host.validRequestor(forSendType: .string, returnType: nil), modifiers)
                XCTAssertFalse(host.writeSelection(to: pasteboard, types: [.string]), modifiers)
                XCTAssertNil(pasteboard.string(forType: .string), modifiers)
                host.mouseDown(with: try mouse(.leftMouseDown, place, window))
                host.mouseDragged(with: try mouse(.leftMouseDragged, CGPoint(x: -40, y: -40), window))
                XCTAssertEqual(drags, 0, modifiers)
                XCTAssertNil(copied(), modifiers)
            }
        }
    }
}
