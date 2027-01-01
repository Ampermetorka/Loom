#if LOOM_PLATFORM_SERVICES
#if os(Windows)
import CLoomHost
import HostInput
#endif
import Foundation

enum HostKeyboard {
    static let selectionDidChange = Notification.Name("WindowsClipboard.keyboardSelectionDidChange")
    #if os(Windows)
    static func connect() -> () -> (all: [String], selected: String?)? {
        loom_keyboard_observe { WindowsPlatform.onMain { NotificationCenter.default.post(name: HostKeyboard.selectionDidChange, object: nil) } }
        return HostInput.languages
    }
    #endif
}
#endif
