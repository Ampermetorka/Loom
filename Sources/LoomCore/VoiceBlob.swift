import CLoomBridge
import Foundation

public struct LoomVoiceBlobOutline: Equatable {
    public struct Curve: Equatable {
        public let control1, control2, end: CGPoint
    }

    public let start: CGPoint
    public let curves: [Curve]

    init(_ values: ArraySlice<Double>) {
        func point(_ i: Int) -> CGPoint { CGPoint(x: values[i], y: values[i + 1]) }
        start = values.isEmpty ? .zero : point(values.endIndex - 2)
        curves = stride(from: values.startIndex, to: values.endIndex, by: 6).map {
            Curve(control1: point($0), control2: point($0 + 2), end: point($0 + 4))
        }
    }
}

public enum LoomVoiceBlobGeometry {
    public static func lerp(_ a: [CGPoint], _ b: [CGPoint], _ t: CGFloat) -> [CGPoint] {
        zip(a, b).map { p, q in CGPoint(x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t) }
    }

    public static func outline(_ points: [CGPoint]) -> LoomVoiceBlobOutline {
        guard !points.isEmpty else { return LoomVoiceBlobOutline([]) }
        let input = points.flatMap { [Double($0.x), Double($0.y)] }
        var output = [Double](repeating: 0, count: points.count * 6)
        guard loom_radial_frames(input, input.count, &output, output.count) == LOOM_BRIDGE_DONE else {
            return LoomVoiceBlobOutline([])
        }
        return LoomVoiceBlobOutline(output[...])
    }
}
