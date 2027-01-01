import LoomCore
@testable import LoomUI
import XCTest

final class MenuKeyPressTests: XCTestCase {
    private func key(_ code: UInt16, _ characters: String = "", _ modifiers: LoomModifierFlags = []) -> InputEventStub {
        InputEventStub(.keyDown, key: code, characters: characters, modifiers: modifiers)
    }

    func testCommandShortcutsNeedOnlyCommandAndFallBackToTheKeyPosition() {
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(for: key(8, "c", .command)), "⌘C")
        XCTAssertEqual(LoomMenuNavigation.keyEquivalent(for: key(8, "с", [.command, .capsLock])), "⌘C")
        XCTAssertNil(LoomMenuNavigation.keyEquivalent(for: key(8, "c", [.command, .shift])))
        XCTAssertNil(LoomMenuNavigation.keyEquivalent(for: key(8, "c")))
    }

    func testReturnKeysMatchTheEntryWithTheSameModifiers() {
        let label = LoomMenuNavigation.returnKeyEquivalent(key: "\r", modifiers: [.command, .shift])
        XCTAssertEqual(label, "⇧⌘↩")
        for code: UInt16 in [36, 76] {
            let press = LoomMenuKeyPress(key(code, "\r", [.command, .shift]))
            XCTAssertEqual(press.key, "return")
            XCTAssertEqual(press.returnKey?.prefix, "⇧⌘")
        }
        XCTAssertNil(LoomMenuKeyPress(key(0, "a", [.command, .shift])).returnKey)
    }

    func testAKeyEventBecomesAPress() {
        XCTAssertEqual(LoomMenuKeyPress(key(125)).key, "down")
        XCTAssertEqual(LoomMenuKeyPress(key(53)).key, "escape")
        let copy = LoomMenuKeyPress(key(8, "c", .command))
        XCTAssertEqual(copy.shortcut, "⌘C")
        XCTAssertTrue(copy.command)
        XCTAssertFalse(copy.isRepeat)
    }

    func testEventKindsReachTheMenuPolicy() {
        let kinds: [(LoomEventKind, LoomMenuEventPolicy.EventKind)] = [
            (.keyDown, .keyDown(53)), (.primaryDown, .leftMouseDown), (.secondaryDown, .rightMouseDown), (.otherDown, .otherMouseDown),
            (.primaryUp, .leftMouseUp), (.secondaryUp, .rightMouseUp), (.moved, .mouseMoved), (.entered, .mouseEntered),
            (.exited, .mouseExited), (.scroll, .scrollWheel), (.otherUp, .other), (.keyUp, .other), (.magnify, .other)
        ]
        for (kind, expected) in kinds {
            let event = key(53)
            event.eventKind = kind
            XCTAssertEqual(LoomMenuEventPolicy.EventKind(event), expected)
        }
    }
}
