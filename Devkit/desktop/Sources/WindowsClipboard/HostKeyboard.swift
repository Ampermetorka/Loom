#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation

enum HostKeyboard {
    static let selectionDidChange = Notification.Name("WindowsClipboard.keyboardSelectionDidChange")
    private static let lock = NSLock()
    private static var found: (all: [String], selected: String?) = ([], nil)

    static func connect() -> () -> (all: [String], selected: String?)? {
        loom_keyboard_observe { WindowsPlatform.onMain { NotificationCenter.default.post(name: HostKeyboard.selectionDidChange, object: nil) } }
        return languages
    }

    private static func languages() -> (all: [String], selected: String?)? {
        lock.withLock {
            found = ([], nil)
            loom_keyboard_languages { language, isSelected in
                HostKeyboard.found.all.append(String(cString: language))
                if isSelected { HostKeyboard.found.selected = HostKeyboard.found.all.last }
            }
            return found
        }
    }
}
#endif
