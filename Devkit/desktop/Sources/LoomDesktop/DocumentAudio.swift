#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomAudio
import LoomRenderer

enum HostAudio {
    static func install() {
        #if !os(Windows)
        loom_host_attend { RunLoopAlarm.attend { _ = RunLoop.main.run(mode: .default, before: .distantPast) } }
        #elseif !LOOM_PLATFORM_SERVICES
        loom_host_attend { RunLoopAlarm.attend(Desktop.runMainQueue) }
        #endif
        if LoomAudio.soundLoader == nil {
            LoomAudio.soundLoader = { name, finish in
                SoundFiles.reportUnknown(name)
                finish(nil)
            }
        }
        LoomAudio.install()
    }
}
#endif
