#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

public enum HostToastError: Error {
    case refused
    case unavailable
}

public final class HostToastBus: WindowsToastBus {
    private static let shared = HostToastBus()
    private static let activated = HostEventObservers<(String, String?)>()
    private static let listing = NSLock()
    private static var listed: Set<String> = []

    private init() {}

    public static func connect(app: String, name: String, icon: String? = nil) -> HostToastBus? {
        let connected = loom_toasts_connect(app, name, icon ?? "", WindowsToast.inputIdentifier) { arguments, typed in
            HostToastBus.activated.notify((String(cString: arguments), String(cString: typed)))
        }
        return connected ? shared : nil
    }

    public var setting: WindowsToastSetting {
        switch loom_toasts_setting() {
        case 1: return .enabled
        case 2: return .disabled
        default: return .unavailable
        }
    }

    public var isUnrestricted: Bool { loom_toasts_unrestricted() }

    public func observe(_ activated: @escaping (_ arguments: String, _ input: String?) -> Void) -> PlatformObservation {
        Self.activated.add { activated($0.0, $0.1) }
    }

    public func show(_ toast: WindowsToast) throws {
        guard loom_toasts_show(toast.xml, toast.tag, toast.group) else { throw HostToastError.refused }
    }

    public func shownTags(in group: String) throws -> Set<String> {
        try Self.listing.withLock {
            Self.listed = []
            guard loom_toasts_list(group, { tag in HostToastBus.listed.insert(String(cString: tag)) }) else { throw HostToastError.unavailable }
            return Self.listed
        }
    }

    public func remove(tag: String, group: String) { loom_toasts_remove(tag, group) }

    public func removeAll() { loom_toasts_clear() }
}
#endif
