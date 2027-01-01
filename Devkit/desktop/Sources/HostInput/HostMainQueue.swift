import CLoomHost
import Foundation

public enum HostMainQueue {
    package static var wake: () -> Void = { loom_host_signal() }

    public static func async(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
        wake()
    }
}
