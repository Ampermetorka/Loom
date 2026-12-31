import Foundation
import LoomGeometry

public enum LoomParabola {
    static func point(from a: CGPoint, to b: CGPoint, elevation: CGFloat, at k: Double) -> CGPoint {
        let x = a.x * (1 - k) + b.x * k
        if abs(a.y - b.y) < 5 && abs(a.x - b.x) < 5 { return CGPoint(x: x, y: a.y * (1 - k) + b.y * k) }
        let m = a.y + (a.y > b.y ? elevation : -elevation)
        return CGPoint(x: x, y: a.y * 2 * (k - 0.5) * (k - 1) - m * 4 * k * (k - 1) + b.y * 2 * k * (k - 0.5))
    }

    public static func points(from a: CGPoint, to b: CGPoint, elevation: CGFloat, count: Int = 10) -> [CGPoint] {
        (0..<count).map { point(from: a, to: b, elevation: elevation, at: Double($0) / Double(count - 1)) }
    }
}

public struct LoomOverlayOptions: Equatable {
    public var then: String?
    let bytes: [UInt8]

    public init(_ value: Value) {
        bytes = LoomRustPacket.compactRecord(value)
        if case let .record(fields) = value, let name = fields["then"]?.asString, !name.isEmpty { then = name }
    }

    public static func rect(_ value: Value) -> CGRect? {
        guard let sides = value.asList, sides.count == 4 else { return nil }
        let n = sides.compactMap { $0.asDouble }
        guard n.count == 4, n.allSatisfy(\.isFinite) else { return nil }
        return CGRect(x: n[0], y: n[1], width: n[2], height: n[3])
    }
}
