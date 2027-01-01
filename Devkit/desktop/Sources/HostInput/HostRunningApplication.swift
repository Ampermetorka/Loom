#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import PlatformServices

public final class HostRunningApplication: PlatformRunningApplication {
    private let process: LoomProcess

    public init?(_ process: LoomProcess) {
        guard process.process != 0 else { return nil }
        self.process = process
    }

    #if os(Windows)
    public var localizedName: String? { HostText.read { loom_process_name(process, $0) } }
    public var bundleIdentifier: String? { HostText.read { loom_process_app(process, $0) } }
    #else
    public var localizedName: String? { nil }
    public var bundleIdentifier: String? { nil }
    #endif
    public var isCurrent: Bool { process.process == UInt32(ProcessInfo.processInfo.processIdentifier) }
    public var isTerminated: Bool { !loom_process_running(process) }
    public var canActivate: Bool { loom_process_can_activate(process) }
    public func activate() { loom_process_activate(process) }
}
#endif
