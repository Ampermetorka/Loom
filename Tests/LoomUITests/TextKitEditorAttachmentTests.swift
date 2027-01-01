import AppKit
import LoomCore
import LoomUI
import XCTest

final class TextKitEditorAttachmentTests: XCTestCase {
    private let notFound = NSRange(location: NSNotFound, length: 0)

    private func makeEditor(width: CGFloat = 300) -> (editor: LoomTextKitEditor, view: LoomMacPageView, window: NSWindow) { textKitEditor(CGSize(width: width, height: 120), inset: CGSize(width: 6, height: 4)) }

    func testInlineAttachmentTakesItsSizeAndReportsItsFrame() throws {
        let (editor, view, _) = makeEditor()
        var reported: [[LoomTextAttachmentFrame]] = []
        editor.onAttachmentFrames = { reported.append($0) }
        view.insertText("a", replacementRange: notFound)
        let before = editor.caretRect(at: 1)
        let emoji = LoomTextInlineAttachment(identifier: "emoji-1", size: CGSize(width: 22, height: 20), baselineOffset: 4, text: "🙂")
        XCTAssertTrue(editor.insertAttachment(emoji))
        view.insertText("b", replacementRange: notFound)
        XCTAssertEqual(editor.string, "a\u{FFFC}b")
        XCTAssertEqual(editor.caretRect(at: 2).minX - before.minX, 22, accuracy: 0.5)

        let frame = try XCTUnwrap(editor.attachmentFrames.first)
        XCTAssertTrue(frame.attachment === emoji)
        XCTAssertEqual(frame.range, NSRange(location: 1, length: 1))
        XCTAssertEqual(frame.frame.size, CGSize(width: 22, height: 20))
        XCTAssertEqual(frame.frame.minX, before.minX, accuracy: 0.5)
        let line = editor.caretRect(at: 0)
        XCTAssertGreaterThanOrEqual(frame.frame.minY, line.minY - 0.5)
        XCTAssertLessThanOrEqual(frame.frame.maxY, line.maxY + 0.5)
        let baseline = editor.layoutManager.location(forGlyphAt: 0).y + editor.layoutManager.lineFragmentRect(forGlyphAt: 0, effectiveRange: nil).minY + 4
        XCTAssertEqual(frame.frame.maxY, baseline + 4, accuracy: 0.5)
        XCTAssertEqual(reported.last, [frame])
        XCTAssertEqual(reported.count, 1)

        editor.select(NSRange(location: 0, length: 0))
        view.insertText("xx", replacementRange: notFound)
        XCTAssertEqual(reported.count, 2)
        XCTAssertEqual(reported.last?.first?.range, NSRange(location: 3, length: 1))
        XCTAssertGreaterThan(reported.last?.first?.frame.minX ?? 0, frame.frame.minX)
        view.undo(nil)
        view.undo(nil)
        XCTAssertEqual(editor.string, "a\u{FFFC}")
    }

    func testAttachmentFramesFollowWrapping() throws {
        let (editor, view, _) = makeEditor(width: 80)
        for index in 0..<6 {
            editor.insertAttachment(LoomTextInlineAttachment(identifier: "e\(index)", size: CGSize(width: 20, height: 20), text: "*"))
        }
        let frames = editor.attachmentFrames
        XCTAssertEqual(frames.count, 6)
        XCTAssertGreaterThan(frames[5].frame.minY, frames[0].frame.minY)
        XCTAssertEqual(frames[0].frame.minX, 6, accuracy: 0.5)
        view.frame.size.width = 300
        editor.layout()
        XCTAssertEqual(editor.attachmentFrames[5].frame.minY, editor.attachmentFrames[0].frame.minY, accuracy: 0.5)
    }

    func testCopyWritesTheAttachmentText() {
        let (editor, view, _) = makeEditor()
        let pasteboard = NSPasteboard(name: NSPasteboard.Name("loom.textkit.attachments.\(UUID().uuidString)"))
        defer { pasteboard.releaseGlobally() }
        editor.pasteboard = pasteboard
        view.insertText("a", replacementRange: notFound)
        editor.insertAttachment(LoomTextInlineAttachment(identifier: "e", size: CGSize(width: 20, height: 20), text: "🙂"))
        view.insertText("b", replacementRange: notFound)
        XCTAssertEqual(editor.plainString(in: NSRange(location: 0, length: 3)), "a🙂b")
        view.selectAll(nil)
        XCTAssertTrue(view.tryToPerform(#selector(NSText.copy(_:)), with: nil))
        XCTAssertEqual(pasteboard.string(forType: .string), "a🙂b")
    }
}
