import CLoomBridge
import LoomBridge
import Foundation

public struct LoomCounterRoll {
    public struct Line: Equatable {
        public let segments: [LoomCounterText.Segment]
        fileprivate let edges: [Double]
        fileprivate var input: LoomRollLine { .init(width: width, origin: origin, last: edges[segments.count]) }
        public let width: Double
        public let origin: Double

        public init?(segments: [LoomCounterText.Segment], edges: [Double], width: Double, origin: Double) {
            guard edges.count == segments.count + 1 else { return nil }
            self.segments = segments
            self.edges = edges
            self.width = width
            self.origin = origin
        }
    }

    public struct Glyph {
        public let text: String
        public let x: Double
        public let advance: Double
        public let pose: LoomContentPose
    }

    private struct Input {
        var parts = [LoomRollPart]()
        var bytes = [UInt8]()

        init(count: Int) {
            parts.reserveCapacity(count)
            bytes.reserveCapacity(count)
        }

        mutating func add(_ segment: LoomCounterText.Segment, _ x: Double) {
            bytes.append(contentsOf: segment.text.utf8)
            parts.append(.init(end: bytes.count, x: x, numeric: segment.numeric ? 1 : 0, separator: segment.decimalSeparator ? 1 : 0))
        }

        mutating func add(_ line: Line) {
            for i in line.segments.indices { add(line.segments[i], line.edges[i]) }
        }
    }

    private var initial: Line?
    private var state: LoomBridgeObject?
    private var count = 0, bytes = 0
    private var end = -Double.infinity

    public init(_ line: Line) { initial = line }

    public func isRunning(at time: Double) -> Bool { time < end }

    public func glyphs(at time: Double) -> [Glyph] {
        if let line = initial {
            return line.segments.indices.map { i in
                Glyph(text: line.segments[i].text, x: line.edges[i], advance: line.edges[i + 1] - line.edges[i], pose: .rest)
            }
        }
        guard let state, count > 0 else { return [] }
        var output = [LoomRollGlyph](repeating: .init(), count: count)
        var text = [UInt8](repeating: 0, count: bytes)
        let n = state.use { loom_counter_glyphs($0, time, &output, count, &text, bytes) }
        var start = 0
        return output.prefix(n).map { g in
            defer { start = g.end }
            return Glyph(text: String(decoding: text[start..<g.end], as: UTF8.self), x: g.x, advance: g.advance,
                         pose: .init(offset: g.offset, scale: g.scale, opacity: g.opacity))
        }
    }

    public mutating func change(to next: Line, reversed: Bool, at time: Double) {
        let split = initial?.segments.count ?? 0
        var input = Input(count: split + next.segments.count)
        if let initial { input.add(initial) }
        input.add(next)
        let result = withExtendedLifetime(state) {
            loom_counter_change(state?.id ?? 0, input.parts, input.parts.count, input.bytes, input.bytes.count,
                                split, initial?.input ?? .init(), next.input, reversed, time)
        }
        guard let updated = try? LoomBridgeObject(result.state) else { return }
        initial = nil
        state = updated
        count = result.state.length
        bytes = result.bytes
        end = result.end
    }
}
