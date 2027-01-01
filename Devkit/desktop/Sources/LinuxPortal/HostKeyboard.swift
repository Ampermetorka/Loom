import CLoomHost
import Foundation
import HostInput
import PlatformServices

enum HostKeyboard {
    static func connect() -> (() -> (all: [String], selected: String?)?)? {
        let connected = loom_keyboard_observe {
            NotificationCenter.default.post(name: Platform.current.input.keyboardSelectionDidChange, object: nil)
        }
        return connected ? HostInput.languages : nil
    }
}
