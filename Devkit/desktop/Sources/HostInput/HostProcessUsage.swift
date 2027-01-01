#if LOOM_PLATFORM_SERVICES && (os(Linux) || os(Windows))
import CLoomHost
import PlatformServices

public final class HostProcessUsage: PlatformProcessUsage {
    public init() {}

    public var cpuSeconds: Double? {
        let usage = loom_process_usage()
        return usage.timed ? usage.seconds : nil
    }

    public var memoryBytes: Int? {
        let usage = loom_process_usage()
        return usage.measured ? Int(exactly: usage.memory) : nil
    }
}
#endif
