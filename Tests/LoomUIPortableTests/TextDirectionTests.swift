import LoomCore
import XCTest
@testable import LoomUI

final class TextDirectionTests: XCTestCase {
    func testRightToLeftScalars() {
        XCTAssertTrue(LoomTextDirection.startsRightToLeft("\u{05D0}"))
        XCTAssertTrue(LoomTextDirection.startsRightToLeft("\u{0627}"))
        XCTAssertFalse(LoomTextDirection.startsRightToLeft("a"))
        XCTAssertFalse(LoomTextDirection.startsRightToLeft("Я"))
    }
}

#if LOOM_PORTABLE
import LoomCompiler
import LoomNavigation

final class EditorArrowTests: XCTestCase {
    func testArrowsVisitEveryPlaceOnceAndStopAtBothEnds() throws {
        let h = "\u{05E9}\u{05DC}\u{05D5}\u{05DD}"
        let lines = ["abc def", "\(h) ab", "ab \(h)", "abc \(h) def", "\(h)a", "\u{0627}\u{0628} iPhone 15", "\(h) 123", "a\u{1F600}\u{05D0}e\u{0301}",
                     "abc \(h)\nab \u{05D0}\u{05D1}\nxy", "\(h) ab\n\u{05D0} cd\n\(h)", "abcd \(h) efgh \(h) ab", "\(h) abcd \(h) efgh \(h)"]
        let window = LoomViewWindow(size: CGSize(width: 500, height: 300)), document = try LoomCompiler.compile("Rect().fillWidth().fillHeight()")
        for (text, width, selecting) in lines.flatMap({ text in [(text, 400, ""), (text, 400, "AndModifySelection"), (text, 60, "")] }) {
            let view = LoomView(document: document, frame: CGRect(x: 0, y: 0, width: width, height: 200), trust: .app), editor = LoomTypesetEditor()
            window.root.addSubview(view)
            editor.attach(to: view)
            editor.setAttributedText(NSAttributedString(string: text, attributes: editor.typingAttributes))
            editor.select(NSRange(location: 0, length: 0))
            func walk(_ direction: String) -> [String] {
                var places = ["\(editor.caretRect(at: editor.head).origin)"]
                while places.count < 2 * text.utf16.count {
                    _ = editor.performCommand("move\(direction)\(selecting):")
                    let place = "\(editor.caretRect(at: editor.head).origin)"
                    if place == places.last { return places }
                    places.append(place)
                }
                XCTFail("the arrow never stops: \(text) \(direction)")
                return places
            }
            let ahead = editor.lines.isRightToLeft(at: 0) ? "Left" : "Right", behind = ahead == "Left" ? "Right" : "Left"
            _ = walk(behind)
            let there = walk(ahead)
            XCTAssertEqual(walk(behind), there.reversed(), text)
            XCTAssertEqual(Set(there).count, there.count, text)
            if width == 400 { XCTAssertEqual(there.count, text.filter { $0 != "\n" }.count + text.split(separator: "\n").count, text) }
        }
    }
}
#endif
