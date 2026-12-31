import Foundation
@testable import LoomUI
import XCTest

final class TextCheckingCommandTests: XCTestCase {
    func testEveryToggleIsACommandThatIsAlwaysAllowed() {
        XCTAssertEqual(TextCheckingToggle.allCases.count, 9)
        for toggle in TextCheckingToggle.allCases {
            XCTAssertEqual(TextCheckingCommand(toggle.rawValue), .toggle(toggle))
            XCTAssertEqual(TextCheckingCommand(toggle.rawValue)?.isAllowed(isEditable: false, textLength: 0), true)
        }
    }

    func testCheckingNeedsTextAndChangingNeedsAnEditableField() {
        for name in ["checkSpelling:", "showGuessPanel:"] {
            XCTAssertEqual(TextCheckingCommand(name)?.isAllowed(isEditable: true, textLength: 0), false, name)
            XCTAssertEqual(TextCheckingCommand(name)?.isAllowed(isEditable: false, textLength: 1), true, name)
        }
        for name in ["ignoreSpelling:", "learnSpelling:", "changeSpelling:"] {
            XCTAssertEqual(TextCheckingCommand(name)?.isAllowed(isEditable: false, textLength: 9), false, name)
            XCTAssertEqual(TextCheckingCommand(name)?.isAllowed(isEditable: true, textLength: 0), true, name)
        }
    }

    func testOtherCommandsAreLeftToTheMenu() {
        for name in ["uppercaseWord:", "startSpeaking:", "checkSpelling", "togglecontinuousSpellChecking:", ""] {
            XCTAssertNil(TextCheckingCommand(name), name)
        }
    }

    func testEveryCheckingItemOfTheMenuIsKnown() {
        func actions(_ items: [TextEditorMenuItem]) -> [String] {
            items.flatMap { item -> [String] in
                switch item {
                case let .command(_, action), let .choice(_, action, _): return [action]
                case let .submenu(_, _, items): return actions(items)
                case .separator, .share, .note: return []
                }
            }
        }
        var menu = TextEditorMenu()
        menu.misspelling = .init(range: NSRange(location: 0, length: 3), word: "teh", guesses: ["the"])
        let known = Set(actions(menu.items).filter { TextCheckingCommand($0) != nil })
        XCTAssertEqual(known, Set(TextCheckingToggle.allCases.map(\.rawValue) + ["checkSpelling:", "showGuessPanel:", "ignoreSpelling:", "learnSpelling:"]))
    }

    func testTypingChecksTheParagraphUpToTheCaret() {
        let text = "one two\nthree 👍 four\n" as NSString
        XCTAssertNil(LoomTextCheckingSession.typedRange(in: text, caret: 0))
        XCTAssertEqual(LoomTextCheckingSession.typedRange(in: text, caret: 3), NSRange(location: 0, length: 3))
        XCTAssertEqual(LoomTextCheckingSession.typedRange(in: text, caret: 8), NSRange(location: 0, length: 8))
        XCTAssertEqual(LoomTextCheckingSession.typedRange(in: text, caret: 16), NSRange(location: 8, length: 8))
        XCTAssertEqual(LoomTextCheckingSession.typedRange(in: text, caret: text.length), NSRange(location: 8, length: text.length - 8))
        XCTAssertNil(LoomTextCheckingSession.typedRange(in: "", caret: 0))
    }

    func testAGuessAppliesOnlyWhileItsWordIsStillThere() {
        let choice = TextEditorSpellingChoice(range: NSRange(location: 4, length: 3), word: "teh", replacement: "the")
        XCTAssertTrue(choice.applies(to: "and teh end"))
        XCTAssertFalse(choice.applies(to: "and the end"))
        XCTAssertFalse(choice.applies(to: "and te"))
        XCTAssertFalse(choice.applies(to: ""))
    }
}
