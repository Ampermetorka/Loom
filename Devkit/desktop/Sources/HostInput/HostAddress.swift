#if os(Linux) || os(Windows)
import CLoomHost
import Foundation

public enum HostAddress {
    public static func current() -> Data? {
        let address = withUnsafeBytes(of: loom_local_address()) { Data($0) }
        return address.contains { $0 != 0 } ? address : nil
    }
}
#endif
