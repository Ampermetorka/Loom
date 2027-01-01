import Foundation
import LoomCore

extension LoomInputEvent {
    var shortcutName: String? { LoomKeyNames.shortcut(keyCode, characters: charactersIgnoringModifiers, modifiers: eventModifiers) }
}

extension LoomPlatformView {
    @_disfavoredOverload public static func keyModifiers(_ flags: LoomModifierFlags) -> Value { flags.names }
}

extension LoomView {
    func ownKeyEvent<Event: LoomInputEvent>(_ event: Event?) -> Event? {
        guard let event, event.eventKind == .keyDown, let window, event.eventWindow === window else { return nil }
        return event
    }
}
