import LoomCore
@testable import LoomUI
import XCTest

final class TextEditorKeysTests: XCTestCase {
    private func command(_ name: String, _ modifiers: LoomModifierFlags = [], on platform: LoomSystem) -> String? {
        let event = InputEventStub(.keyDown, key: LoomKeyNames.code(of: name) ?? 0, modifiers: modifiers)
        if name.count == 1 { event.charactersIgnoringModifiers = name }
        return TextEditorKeys.command(for: event, on: platform)
    }

    func testShortcutsUseOneUnmodifiedLetter() {
        func shortcut(_ text: String?) -> String? {
            TextEditorKeys.command(for: InputEventStub(.keyDown, key: 0, characters: text, modifiers: .command))
        }
        for text in [nil, "a\0", "aa", "á", ""] { XCTAssertNil(shortcut(text)) }
        XCTAssertEqual(shortcut("C"), "copy:")
    }
}
