#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import PlatformServices

final class HostProcessUsage: PlatformProcessUsage {
    var cpuSeconds: Double? {
        let usage = loom_process_usage()
        return usage.timed ? usage.seconds : nil
    }

    var memoryBytes: Int? {
        let usage = loom_process_usage()
        return usage.measured ? Int(exactly: usage.memory) : nil
    }
}
#endif
