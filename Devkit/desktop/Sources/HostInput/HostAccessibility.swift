import CLoomHost
import Foundation
import PlatformServices
#if os(Windows)
import WinSDK
#endif

public final class HostAccessibility: PlatformAccessibility {
    public static var speak: (String) -> Void = { _ in }
    #if os(Linux) || os(Windows)
    public static let shared: HostAccessibility = .init(appearance: .shared, isReading: loom_assistive_observe { HostAccessibility.shared.receive(isReading: $0) })
    #endif

    private let appearance: HostAppearance
    private let lock = NSLock(), readers = HostObservers()
    private var isReading: Bool

    package init(appearance: HostAppearance, isReading: Bool = false) {
        (self.appearance, self.isReading) = (appearance, isReading)
    }

    public var reduceMotion: Bool { appearance.reduceMotion }
    public var reduceTransparency: Bool { appearance.reduceTransparency }
    public var voiceOverEnabled: Bool { lock.withLock { isReading } }
    public var switchControlEnabled: Bool { false }
    public func observeDisplayOptions(_ handler: @escaping () -> Void) -> PlatformObservation { appearance.observeDisplayOptions(handler) }
    public func observeAssistiveTechnology(_ handler: @escaping () -> Void) -> PlatformObservation { readers.add(handler) }

    public var caretBlinkInterval: TimeInterval? {
        #if os(Windows)
        return Self.blinkInterval(GetCaretBlinkTime())
        #else
        return nil
        #endif
    }

    package static func blinkInterval(_ milliseconds: UInt32) -> TimeInterval? {
        switch milliseconds {
        case 0: nil
        case .max: 0
        default: TimeInterval(milliseconds) / 1000
        }
    }

    package func receive(isReading now: Bool) {
        lock.withLock { isReading = now }
        if let changed = readers.pending(()) { HostMainQueue.async(changed) }
    }

    public func announce(_ text: String) {
        var units = 0
        let spoken = text.filter { $0 != "\0" }.trimmingCharacters(in: .whitespacesAndNewlines).prefix {
            units += $0.utf16.count
            return units <= 1024
        }
        if voiceOverEnabled, !spoken.isEmpty { HostMainQueue.async { Self.speak(String(spoken)) } }
    }
}
