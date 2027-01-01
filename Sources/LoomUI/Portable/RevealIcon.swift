import Foundation
import LoomCore

public struct LoomRevealIcon {
    public let layer: LoomPlatformLayer
    public let size: CGSize
    public let verticalOffset: CGFloat
    public let setPlaying: (Bool) -> Void

    static func buttons(_ reply: inout LoomRustReader, _ factory: LoomRevealIconFactory?, _ scale: CGFloat,
                        _ holders: inout [String: (holder: LoomPlatformLayer, icon: LoomRevealIcon)], _ serial: inout Int) -> [Value]? {
        guard let make = factory, !reply.isAtEnd else { return nil }
        for (_, entry) in holders { entry.icon.setPlaying(false) }
        holders.removeAll(keepingCapacity: true)
        var icons: [Value] = []
        while !reply.isAtEnd {
            guard let id = reply.text(), let red = reply.double(), let green = reply.double(), let blue = reply.double(), let alpha = reply.double(), let side = reply.double() else { return nil }
            guard let icon = make(id, .loomSRGB(SIMD4(red, green, blue, alpha)), CGFloat(side), scale) else { icons.append(.null); continue }
            serial += 1
            let name = "swipe:\(serial):\(id)", holder = LoomPlatformLayer()
            icon.layer.frame = CGRect(origin: .zero, size: icon.size)
            holder.addSublayer(icon.layer)
            holders[name] = (holder, icon)
            icon.setPlaying(true)
            icons.append(.list([.string(name), .double(Double(icon.size.width)), .double(Double(icon.size.height)), .double(Double(icon.verticalOffset)), .bool(false)]))
        }
        return icons
    }

    public init(layer: LoomPlatformLayer, size: CGSize, verticalOffset: CGFloat, setPlaying: @escaping (Bool) -> Void) {
        (self.layer, self.size, self.verticalOffset, self.setPlaying) = (layer, size, verticalOffset, setPlaying)
    }
}

public typealias LoomRevealIconFactory = (_ action: String, _ color: LoomColor, _ maxSide: CGFloat, _ displayScale: CGFloat) -> LoomRevealIcon?
