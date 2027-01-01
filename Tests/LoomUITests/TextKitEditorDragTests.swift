import AppKit
import LoomCore
@testable import LoomUI
import XCTest

final class TextKitEditorDragTests: XCTestCase {
    private lazy var host = textKitEditor(CGSize(width: 300, height: 120))
    private var editor: LoomTextKitEditor { host.editor }
    private lazy var board: NSPasteboard = {
        let board = NSPasteboard.withUniqueName()
        addTeardownBlock { board.releaseGlobally() }
        return board
    }()

    private func point(_ index: Int) -> NSPoint {
        let caret = editor.caretRect(at: index)
        return NSPoint(x: caret.minX + 0.5, y: caret.midY)
    }

    func testFileURLWithTextLeavesTheDraftForTheDropTarget() {
        board.setString("file:///tmp/1.png", forType: .fileURL)
        checkFileDrop()
    }

    func testFileNamesWithTextDoNotInsertARejectedFile() {
        board.setPropertyList(["/tmp/1.png"], forType: LoomDropContents.filenames)
        checkFileDrop()
    }

    private func checkFileDrop() {
        board.setString("/tmp/1.png", forType: .string)
        editor.setAttributedText(NSAttributedString(string: "Two examples, shown here"))
        XCTAssertNil(editor.dropOperation(pasteboard: board, at: point(12), fromSelf: false, allowed: .copy))
        XCTAssertNil(editor.performDrop(pasteboard: board, at: point(12), fromSelf: false, allowed: .copy))
        XCTAssertEqual(editor.string, "Two examples, shown here")
    }

    func testAPathDraggedAsTextStillInsertsText() {
        board.setString("/tmp/1.png", forType: .string)
        XCTAssertEqual(editor.performDrop(pasteboard: board, at: .zero, fromSelf: false, allowed: .copy), true)
        XCTAssertEqual(editor.string, "/tmp/1.png")
    }

    func testDropFromAnotherSourceInsertsAndSelectsTheText() {
        XCTAssertEqual(Set(editor.draggedTypes), [.rtf, .string])
        editor.setAttributedText(NSAttributedString(string: "hello world", attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        board.writeObjects([NSAttributedString(string: "big ")])
        XCTAssertEqual(editor.dropOperation(pasteboard: board, at: point(6), fromSelf: false, allowed: [.copy, .generic]), .copy)
        XCTAssertEqual(editor.dropCaretIndex, 6)
        XCTAssertEqual(editor.performDrop(pasteboard: board, at: point(6), fromSelf: false, allowed: [.copy]), true)
        XCTAssertNil(editor.dropCaretIndex)
        XCTAssertEqual(editor.string, "hello big world")
        XCTAssertEqual(editor.selection, NSRange(location: 6, length: 4))
        XCTAssertTrue(host.window.firstResponder === host.view)
        host.view.undo(nil)
        XCTAssertEqual(editor.string, "hello world")
        board.clearContents()
        XCTAssertNil(editor.dropOperation(pasteboard: board, at: point(1), fromSelf: false, allowed: .copy))
    }

    func testATextChangeDuringADragKeepsTheMoveOnTheDraggedText() {
        editor.setAttributedText(NSAttributedString(string: "one two three"))
        editor.draggedRange = NSRange(location: 4, length: 4)
        editor.textStorage.replaceCharacters(in: NSRange(location: 0, length: 0), with: "zero ")
        editor.finishTextDrag(operation: .move)
        XCTAssertEqual(editor.string, "zero one three")
        editor.draggedRange = NSRange(location: 0, length: 5)
        editor.setAttributedText(NSAttributedString(string: "new draft"))
        editor.finishTextDrag(operation: .move)
        XCTAssertEqual(editor.string, "new draft")
    }

    private func selectSourceText(_ text: NSAttributedString) {
        editor.setAttributedText(text)
        editor.select(NSRange(location: 0, length: 4))
        editor.draggedRange = editor.selection
        board.writeObjects([NSAttributedString(string: "one ")])
    }

    func testDraggingTheSelectionWithinTheEditorMovesItAsOneUndoStep() {
        selectSourceText(NSAttributedString(string: "one two three", attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        XCTAssertEqual(editor.dropOperation(pasteboard: board, at: point(2), fromSelf: true, allowed: [.copy, .move]), [])
        XCTAssertEqual(editor.performDrop(pasteboard: board, at: point(8), fromSelf: true, allowed: [.copy, .move]), true)
        XCTAssertEqual(editor.string, "two one three")
        XCTAssertEqual(editor.selection, NSRange(location: 4, length: 4))
        host.view.undo(nil)
        XCTAssertEqual(editor.string, "one two three")
    }

    func testCopyWithinTheEditorKeepsTheOriginalAttributes() {
        let tag = NSAttributedString.Key("tag")
        selectSourceText(NSAttributedString(string: "one two", attributes: [.font: NSFont.systemFont(ofSize: 15), tag: "value"]))
        XCTAssertEqual(editor.performDrop(pasteboard: board, at: point(7), fromSelf: true, allowed: .copy), true)
        editor.finishTextDrag(operation: .copy)
        XCTAssertEqual(editor.string, "one twoone ")
        XCTAssertEqual(editor.selection, NSRange(location: 7, length: 4))
        XCTAssertEqual(editor.attributedText.attribute(tag, at: 7, effectiveRange: nil) as? String, "value")
        host.view.undo(nil)
        XCTAssertEqual(editor.string, "one two")
    }

    func testAMoveTheHostRefusesKeepsTheDraggedText() {
        selectSourceText(NSAttributedString(string: "one two three", attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        editor.shouldChangeText = { _, text in text.length == 0 }
        board.writeObjects([NSAttributedString(string: "one ")])
        XCTAssertEqual(editor.performDrop(pasteboard: board, at: point(8), fromSelf: true, allowed: [.copy, .move]), false)
        XCTAssertEqual(editor.string, "one two three")
        XCTAssertEqual(editor.selection, NSRange(location: 0, length: 4))
    }

    func testMovingTheDragElsewhereRemovesTheSourceText() {
        editor.setAttributedText(NSAttributedString(string: "one two three"))
        editor.draggedRange = NSRange(location: 4, length: 4)
        editor.finishTextDrag(operation: .copy)
        XCTAssertEqual(editor.string, "one two three")
        XCTAssertNil(editor.draggedRange)
        editor.draggedRange = NSRange(location: 4, length: 4)
        editor.finishTextDrag(operation: .move)
        XCTAssertEqual(editor.string, "one three")
        editor.draggedRange = NSRange(location: 0, length: 4)
        editor.finishTextDrag(operation: .delete)
        XCTAssertEqual(editor.string, "three")
    }

    func testScrolledSelectionIncludesTheTrailingLineUntilItShrinks() throws {
        host.view.frame.size.height = 60
        editor.textInset = CGSize(width: 8, height: 6)
        editor.scrollsWithinBounds = true
        editor.setAttributedText(NSAttributedString(string: "a\nb\nc\nd\n", attributes: editor.defaultAttributes))
        editor.scroll(to: editor.maximumScrollOffset)
        XCTAssertGreaterThan(editor.scrollOffset, 0)
        editor.select(NSRange(location: 4, length: 4))
        let end = point(8)
        XCTAssertTrue(editor.pointInSelection(point(4)))
        XCTAssertTrue(editor.pointInSelection(end))
        XCTAssertTrue(editor.paintedArea.contains(end))

        editor.select(NSRange(location: 4, length: 1))
        XCTAssertFalse(editor.pointInSelection(end))
        XCTAssertFalse(editor.paintedArea.contains(end))
        XCTAssertTrue(try XCTUnwrap(editor.invalidatedArea).contains(end))
    }

    func testClickInsideTheSelectionWaitsForADragAndCollapsesOnRelease() {
        editor.setAttributedText(NSAttributedString(string: "one two three", attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        editor.select(NSRange(location: 4, length: 3))
        host.view.mouseDown(with: event(host.view, .leftMouseDown, point(5)))
        XCTAssertEqual(editor.selection, NSRange(location: 4, length: 3))
        host.view.mouseUp(with: event(host.view, .leftMouseUp, point(5)))
        XCTAssertEqual(editor.selection, NSRange(location: 5, length: 0))
    }

    func testDragSelectingBelowTheVisibleAreaAutoscrolls() throws {
        host.view.frame.size.height = 1000
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 300, height: 120))
        scroll.documentView = host.view
        let content = try XCTUnwrap(host.window.contentView)
        content.addSubview(scroll)
        editor.setAttributedText(NSAttributedString(string: (0..<60).map { "line \($0)" }.joined(separator: "\n"), attributes: [.font: NSFont.systemFont(ofSize: 15)]))
        editor.select(NSRange(location: 0, length: 0))
        host.view.mouseDown(with: event(host.view, .leftMouseDown, point(0), at: 0))
        let before = scroll.contentView.bounds.origin.y
        let below = NSPoint(x: host.view.convert(point(0), to: nil).x, y: -30)
        host.view.mouseDragged(with: event(content, .leftMouseDragged, below, at: 0))
        let first = scroll.contentView.bounds.origin.y
        XCTAssertGreaterThan(first, before)
        XCTAssertGreaterThan(editor.selection.length, 0)
        XCTAssertNotNil(LoomDragScroll.timer)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.3))
        XCTAssertGreaterThan(scroll.contentView.bounds.origin.y, first)
        host.view.mouseUp(with: event(content, .leftMouseUp, below, at: 0))
        XCTAssertNil(LoomDragScroll.timer)
    }
}
