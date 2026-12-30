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
    public static let untrusted = VectorLimits(maxNodes: 2_000, maxPoints: 40_000, maxStops: 32, maxDepth: 24, maxGradients: 256, maxClips: 128, maxDash: 16, maxSourceBytes: 256 << 10, maxUseDepth: 4)
    public static let skinIcon = VectorLimits(maxNodes: 256, maxPoints: 8_192, maxStops: 16, maxDepth: 12, maxGradients: 16, maxClips: 16, maxDash: 8, maxSourceBytes: 32 << 10, maxUseDepth: 2)
}

public enum VectorVerb: UInt8 {
    case move, line, quad, cubic, close

    public var pointCount: Int {
        switch self {
        case .move, .line: return 1
        case .quad: return 2
        case .cubic: return 3
        case .close: return 0
        }
    }
}

public enum VectorPaint: Hashable {
    case none
    case color(UInt32)
    case current
    case gradient(Int32)

    public var isNone: Bool { if case .none = self { return true } else { return false } }
}

public struct VectorNode: Hashable {
    public var group = false
    public var end: Int32 = 0
    public var transform: Int32 = -1
    public var opacity: Float = 1
    public var clip: Int32 = -1
    public var verbStart: Int32 = 0
    public var verbCount: Int32 = 0
    public var pointStart: Int32 = 0
    public var fill: VectorPaint = .color(0x0000_00ff)
    public var fillOpacity: Float = 1
    public var evenOdd = false
    public var stroke: VectorPaint = .none
    public var strokeOpacity: Float = 1
    public var strokeWidth: Float = 1
    public var cap: UInt8 = 0
    public var join: UInt8 = 0
    public var miter: Float = 4
    public var dashStart: Int32 = 0
    public var dashCount: Int32 = 0
    public var dashOffset: Float = 0
    public var effect: Int32 = -1

    public var isStroked: Bool { !stroke.isNone && strokeWidth > 0 }

    public init() {}
}

public struct VectorGradient: Hashable {
    public var radial = false
    public var userSpace = false
    public var spread: UInt8 = 0
    public var transform: Int32 = -1
    public var coords: [Float] = []
    public var offsets: [Float] = []
    public var colors: [UInt32] = []

    public init() {}
}

public struct VectorClip: Hashable {
    public var userSpace = true
    public var transform: Int32 = -1
    public var start: Int32 = 0
    public var end: Int32 = 0

    public init() {}
}

public struct VectorContent: Hashable {
    public var width: Float = 0
    public var height: Float = 0
    public var viewBox: [Float] = [0, 0, 0, 0]
    public var align: UInt8 = 5
    public var slice = false
    public var nodes: [VectorNode] = []
    public var clipNodes: [VectorNode] = []
    public var verbs: [UInt8] = []
    public var points: [Float] = []
    public var transforms: [Float] = []
    public var dashes: [Float] = []
    public var gradients: [VectorGradient] = []
    public var clips: [VectorClip] = []
    public var effects: [VectorEffect] = []

    public init() {}

    public var pointCount: Int { points.count / 2 }

    public func transform(_ index: Int32) -> CGAffineTransform {
        let i = Int(index) * 6
        guard index >= 0, i + 6 <= transforms.count else { return .identity }
        let t = transforms
        return CGAffineTransform(a: CGFloat(t[i]), b: CGFloat(t[i + 1]), c: CGFloat(t[i + 2]), d: CGFloat(t[i + 3]), tx: CGFloat(t[i + 4]), ty: CGFloat(t[i + 5]))
    }
}

public final class LoomVector: Hashable {
    public let content: VectorContent
    public let digest: UInt64
    public var renderCache: AnyObject?

    public init(_ content: VectorContent) {
        self.content = content
        var nothing: [UInt8] = []
        self.digest = VectorParts(content).encode(&nothing, from: 0).digest
    }

    init(_ content: VectorContent, digest: UInt64) {
        self.content = content
        self.digest = digest
    }

    public var size: CGSize { CGSize(width: CGFloat(content.width), height: CGFloat(content.height)) }

    public static func == (a: LoomVector, b: LoomVector) -> Bool { a === b || (a.digest == b.digest && a.content == b.content) }
    public func hash(into h: inout Hasher) { h.combine(digest) }

    public func encoded() -> [UInt8] { LoomVector.encodedBytes(content) }

    package static func encodedBytes(_ content: VectorContent) -> [UInt8] {
        var w = Writer()
        encode(content, &w)
        return w.bytes
    }

    public static func decode(_ bytes: [UInt8], limits: VectorLimits = .app) throws -> LoomVector {
        let (vector, end) = try decode(bytes, from: 0, limits: limits)
        guard end == bytes.count else { throw DecodeError(message: "trailing bytes", offset: end) }
        return vector
    }

    static func encode(_ c: VectorContent, _ w: inout Writer) {
        let parts = VectorParts(c), start = w.bytes.count
        var length = 40 + c.verbs.count + (c.points.count + c.transforms.count + c.dashes.count + parts.words.count) * 4 + parts.nodes.reduce(0) { $0 + ($1.stroke_kind == 0 ? 28 : 50) }
        w.bytes += repeatElement(0, count: length)
        length = parts.encode(&w.bytes, from: start).length
        if start + length > w.bytes.count {
            w.bytes += repeatElement(0, count: start + length - w.bytes.count)
            length = parts.encode(&w.bytes, from: start).length
        }
        w.bytes.removeLast(w.bytes.count - start - length)
    }

    package static func decode(_ bytes: [UInt8], from start: Int, limits: VectorLimits = .app, checked: Bool = true) throws -> (vector: LoomVector, end: Int) {
        let limits = LoomVectorLimits(limits)
        var list: [UInt32] = []
        list += repeatElement(0, count: min(max(bytes.count - start, 0), 4096) + 64)
        var read = loom_vector_open(bytes, bytes.count, start, limits, checked, &list, list.count)
        if read.state == LOOM_BRIDGE_DONE && read.count > list.count {
            list += repeatElement(0, count: read.count - list.count)
            read = loom_vector_open(bytes, bytes.count, start, limits, false, &list, list.count)
        }
        guard read.state == LOOM_BRIDGE_DONE else {
            let message = list.lazy.flatMap { word in (0..<4).map { UInt8(truncatingIfNeeded: word >> ($0 * 8)) } }.prefix(read.count)
            throw DecodeError(message: String(decoding: message, as: UTF8.self), offset: read.offset)
        }
        var words = VectorWords(list: list)
        let end = words.long(), digest = words.wide(), verbStart = words.long()
        var c = VectorContent()
        (c.width, c.height) = (words.float(), words.float())
        c.viewBox = [words.float(), words.float(), words.float(), words.float()]
        (c.align, c.slice) = (UInt8(truncatingIfNeeded: words.next()), words.next() != 0)
        let verbs = words.size(), points = words.size(), transforms = words.size(), dashes = words.size()
        let clipNodes = words.size(), nodes = words.size(), gradients = words.size(), clips = words.size(), effects = words.size()
        c.clipNodes = words.many(clipNodes) { $0.node() }
        c.nodes = words.many(nodes) { $0.node() }
        (c.points, c.transforms, c.dashes) = (words.floats(points), words.floats(transforms), words.floats(dashes))
        c.gradients = words.many(gradients) { $0.gradient() }
        c.clips = words.many(clips) { $0.clip() }
        c.effects = words.many(effects) { $0.effect() }
        c.verbs = Array(bytes[verbStart..<verbStart + verbs])
        return (LoomVector(c, digest: digest), end)
    }
}

extension LoomVectorLimits {
    init(_ l: VectorLimits) {
        self.init(max_nodes: l.maxNodes, max_points: l.maxPoints, max_stops: l.maxStops, max_depth: l.maxDepth, max_gradients: l.maxGradients, max_clips: l.maxClips, max_dash: l.maxDash, max_source_bytes: l.maxSourceBytes, max_use_depth: l.maxUseDepth)
    }
}

private struct VectorWords {
    var list: [UInt32]
    var at = 0

    @inline(__always) mutating func next() -> UInt32 { at += 1; return list[at - 1] }
    @inline(__always) mutating func int() -> Int32 { Int32(bitPattern: next()) }
    @inline(__always) mutating func float() -> Float { Float(bitPattern: next()) }
    @inline(__always) mutating func size() -> Int { Int(next()) }
    mutating func wide() -> UInt64 { UInt64(next()) | UInt64(next()) << 32 }
    mutating func long() -> Int { Int(truncatingIfNeeded: wide()) }

    mutating func floats(_ count: Int) -> [Float] {
        guard count > 0 else { return [] }
        var out: [Float] = []
        out += repeatElement(0, count: count)
        fill(&out)
        at += count
        return out
    }

    @inline(never)
    private func fill(_ out: inout [Float]) {
        let from = at
        for place in out.indices { out[place] = Float(bitPattern: list[from &+ place]) }
    }

    mutating func node() -> VectorNode {
        var n = VectorNode()
        (n.group, n.evenOdd) = (next() != 0, next() != 0)
        (n.cap, n.join) = (UInt8(truncatingIfNeeded: next()), UInt8(truncatingIfNeeded: next()))
        n.fill = VectorPaint(UInt8(truncatingIfNeeded: next()), next())
        n.stroke = VectorPaint(UInt8(truncatingIfNeeded: next()), next())
        (n.end, n.transform, n.clip, n.effect) = (int(), int(), int(), int())
        (n.verbStart, n.verbCount, n.pointStart) = (int(), int(), int())
        (n.dashStart, n.dashCount) = (int(), int())
        (n.opacity, n.fillOpacity, n.strokeOpacity) = (float(), float(), float())
        (n.strokeWidth, n.miter, n.dashOffset) = (float(), float(), float())
        return n
    }

    @inline(__always)
    mutating func many<T>(_ count: Int, _ read: (inout VectorWords) -> T) -> [T] {
        guard count > 0 else { return [] }
        var out: [T] = []
        out.reserveCapacity(count)
        for _ in 0..<count { out.append(read(&self)) }
        return out
    }

    mutating func gradient() -> VectorGradient {
        var g = VectorGradient()
        let flags = next()
        (g.radial, g.userSpace, g.spread, g.transform) = (flags & 1 != 0, flags & 2 != 0, UInt8(flags >> 2), int())
        let stops = Int(next())
        g.coords = many(g.radial ? 6 : 4) { $0.float() }
        g.offsets.reserveCapacity(stops)
        g.colors.reserveCapacity(stops)
        for _ in 0..<stops {
            g.offsets.append(float())
            g.colors.append(next())
        }
        return g
    }

    mutating func clip() -> VectorClip {
        var c = VectorClip()
        (c.userSpace, c.transform, c.start, c.end) = (next() != 0, int(), int(), int())
        return c
    }

    mutating func effect() -> VectorEffect {
        var e = VectorEffect()
        e.blur = float()
        let flags = next()
        (e.isLinear, e.drawsSource) = (flags & 1 != 0, flags & 2 != 0)
        e.shadows = many(Int(next())) {
            var s = VectorShadow()
            (s.dx, s.dy, s.blur, s.color) = ($0.float(), $0.float(), $0.float(), $0.next())
            let kind = $0.next()
            (s.isInner, s.isSolid, s.isCutOut) = (kind & 1 != 0, kind & 2 != 0, kind & 4 != 0)
            return s
        }
        return e
    }
}

private extension VectorPaint {
    @inline(__always)
    init(_ kind: UInt8, _ value: UInt32) {
        switch kind {
        case 0: self = .none
        case 1: self = .color(value)
        case 2: self = .current
        default: self = .gradient(Int32(bitPattern: value))
        }
    }

    @inline(__always)
    var parts: (kind: UInt8, value: UInt32) {
        switch self {
        case .none: (0, 0)
        case let .color(color): (1, color)
        case .current: (2, 0)
        case let .gradient(index): (3, UInt32(bitPattern: index))
        }
    }
}

private extension VectorNode {
    @inline(__always)
    var flat: LoomVectorNode {
        let fill = fill.parts, stroke = stroke.parts
        return LoomVectorNode(is_group: group, is_even_odd: evenOdd, cap: cap, join: join, fill_kind: fill.kind, stroke_kind: stroke.kind, end: end, transform: transform, clip: clip, verb_start: verbStart, verb_count: verbCount, point_start: pointStart, dash_start: dashStart, dash_count: dashCount, effect: effect, fill: fill.value, stroke: stroke.value, opacity: opacity, fill_opacity: fillOpacity, stroke_opacity: strokeOpacity, stroke_width: strokeWidth, miter: miter, dash_offset: dashOffset)
    }
}

private struct VectorParts {
    let content: VectorContent
    let nodes: [LoomVectorNode]
    var words: [UInt32] = []
    var head = LoomVectorHead()

    init(_ c: VectorContent) {
        content = c
        nodes = (c.clipNodes.isEmpty ? c.nodes : c.clipNodes + c.nodes).map(\.flat)
        for g in c.gradients {
            let stops = g.offsets.count == g.colors.count ? g.offsets.count : 0
            let coords = g.coords.count == (g.radial ? 6 : 4) ? g.coords : Array(repeating: .nan, count: g.radial ? 6 : 4)
            words += [(g.radial ? 1 : 0) | (g.userSpace ? 2 : 0) | UInt32(g.spread) << 2, UInt32(bitPattern: g.transform), UInt32(stops)]
            for f in coords { words.append(f.bitPattern) }
            for i in 0..<stops { words += [g.offsets[i].bitPattern, g.colors[i]] }
        }
        for k in c.clips { words += [k.userSpace ? 1 : 0, UInt32(bitPattern: k.transform), UInt32(bitPattern: k.start), UInt32(bitPattern: k.end)] }
        for e in c.effects {
            words += [e.blur.bitPattern, UInt32(e.kind), UInt32(e.shadows.count)]
            for s in e.shadows { words += [s.dx.bitPattern, s.dy.bitPattern, s.blur.bitPattern, s.color, UInt32(s.kind)] }
        }
        let box = c.viewBox.count == 4 ? c.viewBox : Array(repeating: .nan, count: 4)
        (head.width, head.height, head.align, head.is_slice) = (c.width, c.height, c.align, c.slice)
        head.view_box = (box[0], box[1], box[2], box[3])
        (head.verbs, head.points, head.transforms, head.dashes) = (c.verbs.count, c.points.count, c.transforms.count, c.dashes.count)
        (head.clip_nodes, head.nodes, head.words) = (c.clipNodes.count, c.nodes.count, words.count)
        (head.gradients, head.clips, head.effects) = (c.gradients.count, c.clips.count, c.effects.count)
    }

    func encode(_ output: inout [UInt8], from start: Int) -> LoomVectorEncoded {
        loom_vector_encode(head, content.verbs, content.points, content.transforms, content.dashes, nodes, words, &output, output.count, start)
    }
}
