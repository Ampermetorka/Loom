import CLoomHost
import Foundation
import PlatformServices

public final class HostAppearance: PlatformAppearanceSource, PlatformAccentSource {
    #if os(Linux) || os(Windows)
    public static let shared: HostAppearance = .init(loom_appearance_observe { HostAppearance.shared.receive($0, look: $1, display: $2) })
    #endif

    private let lock = NSLock(), looks = HostObservers(), displays = HostObservers()
    private var state: LoomAppearance

    package init(_ state: LoomAppearance = LoomAppearance()) { self.state = state }

    private var current: LoomAppearance { lock.withLock { state } }
    public var effectiveAppearance: PlatformAppearance { current.dark ? .dark : .light }
    public var reduceMotion: Bool { current.reduced_motion }
    public var reduceTransparency: Bool { current.reduced_transparency }
    public var platformAccentColor: PlatformDeviceRGBA? {
        let color = current
        return color.alpha > 0 ? (red: CGFloat(color.red), green: CGFloat(color.green), blue: CGFloat(color.blue), alpha: CGFloat(color.alpha)) : nil
    }

    public func observeAppearance(_ handler: @escaping () -> Void) -> PlatformObservation { looks.add(handler) }
    public func observeDisplayOptions(_ handler: @escaping () -> Void) -> PlatformObservation { displays.add(handler) }

    package func receive(_ now: LoomAppearance, look: Bool, display: Bool) {
        lock.withLock { state = now }
        for changed in [look ? looks.pending(()) : nil, display ? displays.pending(()) : nil] {
            if let changed { HostMainQueue.async(changed) }
        }
    }
}
