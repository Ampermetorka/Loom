import CLoomHost
import Foundation
import PlatformLinux
import PlatformServices

final class HostAppearance: DesktopAppearance<PortalRGB>, PlatformAccentSource {
    private let read: () -> LoomPortalAppearance
    private var observation: PlatformObservation?

    init(
        read: @escaping () -> LoomPortalAppearance = loom_portal_appearance,
        observe: ((@escaping () -> Void) -> PlatformObservation)? = nil,
        deliver: @escaping (@escaping () -> Void) -> Void = HostMainQueue.async
    ) {
        self.read = read
        super.init(initialState: Self.state(read()), deliver: deliver)
        observation = observe? { [weak self] in self?.refresh() }
    }

    deinit { observation?.cancel() }

    var platformAccentColor: PlatformDeviceRGBA? {
        guard let color = accent else { return nil }
        return (red: CGFloat(color.red), green: CGFloat(color.green), blue: CGFloat(color.blue), alpha: 1)
    }

    func refresh() {
        apply(Self.state(read()))
    }

    private static func state(_ raw: LoomPortalAppearance) -> DesktopAppearanceState<PortalRGB> {
        DesktopAppearanceState(
            effectiveAppearance: raw.color_scheme == 1 ? .dark : .light,
            accent: raw.has_accent ? PortalRGB(red: raw.red, green: raw.green, blue: raw.blue) : nil,
            reduceMotion: raw.reduced_motion,
            reduceTransparency: raw.high_contrast
        )
    }
}
