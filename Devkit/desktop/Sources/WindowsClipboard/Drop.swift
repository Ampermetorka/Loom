import CLoomHost
import Foundation

enum WindowsFormat {
    static func path(_ url: URL) -> String? {
        let address = Array(url.absoluteString.utf8)
        var path = [UInt8](repeating: 0, count: address.count)
        let count = loom_file_path(address, address.count, &path, path.count)
        return count > 0 ? String(decoding: path.prefix(count), as: UTF8.self) : nil
    }
}
