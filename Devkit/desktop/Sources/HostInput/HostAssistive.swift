#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices

public final class HostAssistive {
    private let isRunning: () -> Bool
    private let changes: HostObservers
    private let speak: (String) -> Void

    public init(isRunning: @escaping () -> Bool, changes: HostObservers, speak: @escaping (String) -> Void) {
        (self.isRunning, self.changes, self.speak) = (isRunning, changes, speak)
    }

    public var screenReaderEnabled: Bool { isRunning() }
    public func observeChanges(_ handler: @escaping () -> Void) -> PlatformObservation { changes.add(handler) }
    public func announce(_ text: String) { speak(text) }
}

#if os(Linux) || os(Windows)
extension HostAssistive {
    private static let nativeChanges = HostObservers(start: { _ = loom_assistive_observe { HostAssistive.changed() } }, stop: { loom_assistive_stop() })

    public convenience init(speak: @escaping (String) -> Void) {
        self.init(isRunning: { loom_assistive_screen_reader() }, changes: Self.nativeChanges, speak: speak)
    }

    public static func changed() {
        DispatchQueue.global(qos: .utility).async {
            nativeChanges.notify()
            loom_host_signal()
        }
    }
}
#endif
#endif
