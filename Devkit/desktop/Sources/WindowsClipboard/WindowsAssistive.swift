#if LOOM_PLATFORM_SERVICES
import CLoomHost
import HostInput
import PlatformWindows

extension HostAssistive: WindowsAssistiveSource {
    convenience init() {
        #if os(Windows)
        self.init { text in WindowsPlatform.onMain { WindowsPlatform.speak(text) } }
        #else
        self.init(isRunning: { false }, changes: HostObservers()) { WindowsPlatform.speak($0) }
        #endif
    }

    public func currentAssistiveState() -> WindowsAssistiveState {
        WindowsAssistiveState(screenReaderEnabled: screenReaderEnabled)
    }
}
#endif
