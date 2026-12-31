import HostInput
import PlatformLinux
import PlatformServices

final class PortalAccessibilitySource: LinuxAccessibilitySource {
    private let appearance: DesktopAppearance<PortalRGB>?
    private let assistive: HostAssistive?

    init(appearance: DesktopAppearance<PortalRGB>?, assistive: HostAssistive?) {
        self.appearance = appearance
        self.assistive = assistive
    }

    func currentState() -> LinuxAccessibilityState {
        LinuxAccessibilityState(reduceMotion: appearance?.reduceMotion ?? false,
                                reduceTransparency: appearance?.reduceTransparency ?? false,
                                screenReaderEnabled: assistive?.screenReaderEnabled ?? false)
    }

    func observeChanges(_ handler: @escaping () -> Void) -> PlatformObservation {
        let observations = [appearance?.observeDisplayOptions(handler), assistive?.observeChanges(handler)]
        return PlatformBlockObservation { observations.forEach { $0?.cancel() } }
    }

    func announce(_ text: String) { assistive?.announce(text) }
}
