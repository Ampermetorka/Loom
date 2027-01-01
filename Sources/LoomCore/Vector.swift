import CLoomBridge
import LoomBridge
import LoomGeometry

public struct VectorLimits: Hashable {
    public var maxNodes: Int
    public var maxPoints: Int
    public var maxStops: Int
    public var maxDepth: Int
    public var maxGradients: Int
    public var maxClips: Int
    public var maxDash: Int
    public var maxSourceBytes: Int
    public var maxUseDepth: Int

    public static let app = VectorLimits(maxNodes: 50_000, maxPoints: 1_000_000, maxStops: 256, maxDepth: 48, maxGradients: 4_096, maxClips: 4_096, maxDash: 32, maxSourceBytes: 8 << 20, maxUseDepth: 8)
    public static let skinIcon = VectorLimits(maxNodes: 256, maxPoints: 8_192, maxStops: 16, maxDepth: 12, maxGradients: 16, maxClips: 16, maxDash: 8, maxSourceBytes: 32 << 10, maxUseDepth: 2)
}

public final class LoomVector: Hashable {
    public let digest: UInt64
    public let size: CGSize
    public let solidColor: UInt32?
    package let fit: CGAffineTransform
    private let bytes: [UInt8]

    private init(_ read: LoomVectorRead, bytes: [UInt8]) {
        (digest, self.bytes) = (read.digest, bytes)
        size = CGSize(width: CGFloat(read.width), height: CGFloat(read.height))
        solidColor = read.solid_color == 0 ? nil : read.solid_color
        fit = CGAffineTransform(a: read.scale.0, b: 0, c: 0, d: read.scale.1, tx: read.origin.0, ty: read.origin.1)
    }

    public static func == (a: LoomVector, b: LoomVector) -> Bool { a === b || (a.digest == b.digest && a.bytes == b.bytes) }
    public func hash(into h: inout Hasher) { h.combine(digest) }

    public func encoded() -> [UInt8] { bytes }

    public static func decode(_ bytes: [UInt8], limits: VectorLimits = .app) throws -> LoomVector {
        let (vector, end) = try decode(bytes, from: 0, limits: limits)
        guard end == bytes.count else { throw DecodeError(message: "trailing bytes", offset: end) }
        return vector
    }

    package static func decode(_ bytes: [UInt8], from start: Int, limits: VectorLimits = .app, checked: Bool = true) throws -> (vector: LoomVector, end: Int) {
        let read = loom_vector_open(bytes, bytes.count, start, LoomVectorLimits(limits), checked)
        guard read.state == LOOM_BRIDGE_DONE else {
            throw DecodeError(message: String(decoding: (try? read.refusal.bytes()) ?? [], as: UTF8.self), offset: read.position)
        }
        let own = start == 0 && read.position == bytes.count ? bytes : Array(bytes[start ..< read.position])
        return (LoomVector(read, bytes: own), read.position)
    }
}

extension LoomVectorLimits {
    init(_ l: VectorLimits) {
        self.init(max_nodes: l.maxNodes, max_points: l.maxPoints, max_stops: l.maxStops, max_depth: l.maxDepth, max_gradients: l.maxGradients, max_clips: l.maxClips, max_dash: l.maxDash, max_source_bytes: l.maxSourceBytes, max_use_depth: l.maxUseDepth)
    }
}
