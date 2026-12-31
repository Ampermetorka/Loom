#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices
import PlatformWindows
import WinSDK

private enum HostProcessText {
    private static let lock = NSLock()
    fileprivate static var found: String?

    static func read(_ ask: () -> Void) -> String? {
        lock.withLock {
            found = nil
            ask()
            return found
        }
    }
}

final class HostRunningApplication: PlatformRunningApplication {
    private let process: LoomProcess

    init?(_ process: LoomProcess) {
        guard process.process != 0 else { return nil }
        self.process = process
    }

    var localizedName: String? { HostProcessText.read { loom_process_name(process) { HostProcessText.found = String(cString: $0) } } }
    var bundleIdentifier: String? { HostProcessText.read { loom_process_app(process) { HostProcessText.found = String(cString: $0) } } }
    var isCurrent: Bool { process.process == GetCurrentProcessId() }
    var isTerminated: Bool { !loom_process_running(process) }
    var canActivate: Bool { loom_process_can_activate(process) }
    func activate() { loom_process_activate(process) }
}

final class HostProcessShell {
    private static let lock = NSLock()
    private static var listed: [WindowsShareWindow] = []

    func title(of handle: UInt) -> String? {
        HostProcessText.read { loom_process_window_title(UInt64(handle)) { HostProcessText.found = String(cString: $0) } }
    }

    func visibleWindows() -> [WindowsShareWindow] {
        Self.lock.withLock {
            Self.listed = []
            loom_process_visible_windows { HostProcessShell.list($0, String(cString: $1)) }
            return Self.listed
        }
    }

    private static func list(_ window: LoomProcessWindow, _ className: String) {
        guard window.handle != 0, let process = Int32(exactly: window.process) else { return }
        let record = WindowsWindowRecord(handle: UInt(window.handle), processIdentifier: process, isEnabled: window.enabled, isVisible: window.visible,
                                         isCloaked: window.cloaked, isToolWindow: window.tool, isTopLevel: window.top_level, isMinimized: window.minimized,
                                         isLastActive: window.last_active)
        let bounds = WindowsRect(left: Int(window.left), top: Int(window.top), right: Int(window.right), bottom: Int(window.bottom))
        listed.append(WindowsShareWindow(window: record, className: className, bounds: bounds, hasOwner: window.owned, isAppWindow: window.app))
    }
}
#endif
