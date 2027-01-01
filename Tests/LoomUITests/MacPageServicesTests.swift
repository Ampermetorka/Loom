import AppKit
import XCTest
import LoomApp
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
}
