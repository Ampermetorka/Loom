#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformWindows

final class HostProcessShell: WindowsProcessShell {
    private static let lock = NSLock()
    private static var text: String?

    var currentProcessIdentifier: Int32 { ProcessInfo.processInfo.processIdentifier }

    func process(_ processIdentifier: Int32) -> WindowsProcessRecord? {
        guard let id = UInt32(exactly: processIdentifier) else { return nil }
        var started: Int64 = -1
        let name = Self.read { started = loom_process_start(id) { HostProcessShell.text = String(cString: $0) } }
        guard let start = UInt64(exactly: started) else { return nil }
        return WindowsProcessRecord(startTime: start, displayName: name,
                                    appUserModelID: Self.read { loom_process_app(id) { HostProcessShell.text = String(cString: $0) } })
    }

    func foregroundWindow() -> WindowsWindowRecord? { record(loom_process_foreground()) }

    func windows(of processIdentifier: Int32) -> [WindowsWindowRecord] {
        guard let id = UInt32(exactly: processIdentifier) else { return [] }
        return (0..<loom_process_windows(id)).compactMap { record(loom_process_window($0)) }
    }

    func restore(_ handle: UInt) -> Bool { loom_process_restore(UInt64(handle)) }

    func focus(_ handle: UInt) -> Bool { loom_process_focus(UInt64(handle)) }

    private func described(_ window: LoomProcessWindow) -> WindowsWindowRecord? {
        guard window.handle != 0, let process = Int32(exactly: window.process) else { return nil }
        return WindowsWindowRecord(handle: UInt(window.handle), processIdentifier: process, isEnabled: window.enabled, isVisible: window.visible,
                                   isCloaked: window.cloaked, isToolWindow: window.tool, isTopLevel: window.top_level, isMinimized: window.minimized,
                                   isLastActive: window.last_active)
    }

    private func record(_ window: LoomProcessWindow, fallbackProcess: UInt32 = 0) -> WindowsWindowRecord? {
        guard var record = described(window) else { return nil }
        record.displayName = Self.read { loom_process_frame_title(window.handle, fallbackProcess) { HostProcessShell.text = String(cString: $0) } }
        record.appUserModelID = Self.read { loom_process_window_app(window.handle) { HostProcessShell.text = String(cString: $0) } }
        return record
    }

    private static func bounds(_ window: LoomProcessWindow) -> WindowsRect {
        WindowsRect(left: Int(window.left), top: Int(window.top), right: Int(window.right), bottom: Int(window.bottom))
    }

    func title(of handle: UInt) -> String? {
        Self.read { loom_process_window_title(UInt64(handle)) { HostProcessShell.text = String(cString: $0) } }
    }

    func visibleWindows() -> [WindowsShareWindow] {
        (0..<loom_process_visible_windows()).compactMap { index in
            let window = loom_process_window(index)
            let className = Self.read { loom_process_window_class(index) { HostProcessShell.text = String(cString: $0) } }
            return described(window).map {
                WindowsShareWindow(window: $0, className: className ?? "", bounds: Self.bounds(window), hasOwner: window.owned, isAppWindow: window.app)
            }
        }
    }

    private static func read(_ ask: () -> Void) -> String? {
        lock.withLock {
            text = nil
            ask()
            return text
        }
    }
}

extension HostProcessShell: WindowsWindowSource {
    func window(_ handle: UInt) -> WindowsWindowDetails? {
        let window = loom_process_find_window(UInt64(handle))
        guard let found = record(window, fallbackProcess: window.process) else { return nil }
        return WindowsWindowDetails(window: found, title: title(of: handle), visibleBounds: Self.bounds(window), isTopmost: window.topmost)
    }
}
#endif
