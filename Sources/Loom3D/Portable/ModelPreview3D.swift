import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

public extension Loom3D {
    static func modelPixels(in page: LoomRustSession, viewport: CGSize, width: Int, height: Int, payload: Data) -> [UInt8]? {
        guard let handle = page.handle, width > 0, height > 0 else { return nil }
        let head = LoomRustPacket(.list([.string("modelPixels"), .double(viewport.width), .double(viewport.height), .int(width), .int(height)])).bytes
        var data = Array("LPB1".utf8) + [0, 8, 16, 24].map { UInt8(truncatingIfNeeded: head.count >> $0) } + head
        data.append(contentsOf: payload)
        return try? handle.use { loom_page_observe($0, data, data.count) }.bytes()
    }
}
