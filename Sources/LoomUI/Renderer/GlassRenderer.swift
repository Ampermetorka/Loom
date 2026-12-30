import CLoomHost
import Foundation
import LoomCore

struct GlassKey: Equatable {
    var numbers: [Double]
    var text: [String]
}

struct GlassCacheID: Hashable {
    public var element: ObjectIdentifier
    var part: Int
}

final class GlassRenderer {
    var send: ([UInt8]) -> Bool = { loom_glass_paint($0, $0.count) }
    var keyWindow: () -> Bool = { GlassHost.capturing || RenderWindows.current.isActive }
    private(set) var builds = 0
    private(set) var paints = 0
    private(set) var contentCaptures = 0
    private(set) var contentBuilds = 0
    private var cache: [GlassCacheID: (key: GlassKey, bytes: [UInt8]?, frame: Int)] = [:]
    private var frame = 0
    private var captures = false
    private var refused = false

    func capture(_ body: () -> Void) -> Bool {
        let outer = (captures, refused)
        (captures, refused) = (true, false)
        body()
        let holds = !refused
        (captures, refused) = (outer.0, outer.1 || refused)
        return holds
    }

    var enabled: Bool { GlassSetting.active == .gpui }

    func draw(_ id: GlassCacheID, _ key: GlassKey, build: () -> [UInt8]?) -> Bool {
        guard !captures else {
            refused = true
            return false
        }
        var key = key
        key.numbers += [Double(GlassHost.size.width), Double(GlassHost.size.height), GlassHost.scale]
        let bytes: [UInt8]?
        if let kept = cache[id], kept.key == key {
            bytes = kept.bytes
        } else {
            builds += 1
            bytes = build()
        }
        cache[id] = (key, bytes, frame)
        guard let bytes else { return false }
        if bytes.isEmpty { return true }
        paints += 1
        return send(bytes)
    }
}
