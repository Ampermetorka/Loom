import AppKit
import LoomCore
import XCTest
@testable import LoomUI

private extension LoomMenuNavigation {
    static func returnKeySelection(_ entries: [LoomMenuEntry], selected: Int?, event: NSEvent) -> Int? {
        var keyboard = LoomMenuKeyboard(submenus: false)
        guard case let .activate(row) = keyboard.press(LoomMenuKeyPress(event), entries: entries, selected: selected) else { return nil }
        return row
    }
}

final class MenuReturnKeyTests: XCTestCase {
    private func event(_ key: UInt16 = 36, _ flags: NSEvent.ModifierFlags = [], repeatKey: Bool = false, type: NSEvent.EventType = .keyDown) -> NSEvent {
        NSEvent.keyEvent(with: type, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: key == 76 ? "\u{3}" : "\r", charactersIgnoringModifiers: key == 76 ? "\u{3}" : "\r", isARepeat: repeatKey, keyCode: key)!
    }

    func testNativeReturnLabelsPreserveExactModifiers() {
        XCTAssertEqual(LoomMenuNavigation.returnKeyEquivalent(key: "\r", modifiers: [.command, .shift]), "⇧⌘↩")
        XCTAssertEqual(LoomMenuNavigation.returnKeyEquivalent(key: "\u{3}", modifiers: [.control, .option, .shift, .command]), "⌃⌥⇧⌘⌤")
        XCTAssertEqual(LoomMenuNavigation.returnKeyEquivalent(key: "\r", modifiers: [.capsLock, .numericPad, .function]), "↩")
        XCTAssertNil(LoomMenuNavigation.returnKeyEquivalent(key: "s", modifiers: .command))
    }

    func testIrrelevantFlagsDoNotPreventExactTarget() {
        let entries = [LoomMenuEntry(title: "Silent", key: "⇧⌘↩")]
        XCTAssertEqual(LoomMenuNavigation.returnKeySelection(entries, selected: nil, event: event(76, [.command, .shift, .capsLock, .numericPad, .function])), 0)
    }

    func testNonReturnAndKeyUpEventsDoNotSelect() {
        let entries = [LoomMenuEntry(title: "Silent", key: "⇧⌘↩")]
        XCTAssertNil(LoomMenuNavigation.returnKeySelection(entries, selected: 0, event: event(1, [.command, .shift])))
        XCTAssertNil(LoomMenuNavigation.returnKeySelection(entries, selected: 0, event: event(36, [.command, .shift], type: .keyUp)))
    }

    func testLetterEquivalentsDoNotMatchWithExtraModifiers() {
        for extra in [NSEvent.ModifierFlags.shift, .option, .control] {
            XCTAssertNil(LoomMenuNavigation.keyEquivalent(for: event(8, [.command, extra])))
            XCTAssertNil(LoomMenuNavigation.keyEquivalent(for: event(1, [.command, extra])))
        }
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(for: event(8, [.command, .capsLock])), "⌘C")
    }
}
