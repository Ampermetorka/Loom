#if os(Windows)
import CLoomHost
import Foundation
import LoomRenderer
#if LOOM_PLATFORM_SERVICES
import PlatformServices
#endif
import ucrt

enum SystemTimeZone {
    static func use() {
        guard ProcessInfo.processInfo.environment["TZ"] == nil else { return }
        loom_time_zone { name in
            #if LOOM_PLATFORM_SERVICES
            let name = FoundationTimeZone.usableIdentifier(String(cString: name))
            #endif
            guard _putenv_s("TZ", name) == 0 else { return }
            NSTimeZone.resetSystemTimeZone()
            NSTimeZone.default = .current
            _ = _putenv_s("TZ", "")
        }
    }

    static func follow() {
        loom_region_observe {
            DispatchQueue.main.async { SystemTimeZone.refresh() }
            loom_host_signal()
        }
    }

    private static func refresh() {
        let previous = TimeZone.current.identifier
        use()
        if TimeZone.current.identifier != previous { NotificationCenter.default.post(name: .NSSystemTimeZoneDidChange, object: nil) }
        #if LOOM_PLATFORM_SERVICES
        SystemLanguage.refresh()
        #endif
    }
}
#endif
