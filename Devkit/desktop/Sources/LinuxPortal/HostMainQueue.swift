import CLoomHost
import Foundation

enum HostMainQueue {
    static var wake: () -> Void = { loom_host_signal() }

    static func async(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
        wake()
    }
}
