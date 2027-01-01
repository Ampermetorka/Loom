#if os(Linux) || os(Windows)
import CLoomHost
import Foundation

extension HostInput {
    private static let lock = NSLock()
    private static var found: (all: [String], selected: String?) = ([], nil)

    package static func languages() -> (all: [String], selected: String?)? {
        lock.withLock {
            found = ([], nil)
            loom_keyboard_languages { language, isSelected in
                HostInput.found.all.append(String(cString: language))
                if isSelected { HostInput.found.selected = HostInput.found.all.last }
            }
            return found
        }
    }
}
#endif
