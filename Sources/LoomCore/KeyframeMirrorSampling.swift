public enum LoomKeyframeMirrorSampling {
    public static let keyPrefix = "loom.mirror."
    public static let maskName = "loom.mirror.mask"

    public struct TransformSample: Equatable {
        public let x, y, scaleX, scaleY, angleRadians: Double

        func blended(_ to: TransformSample, _ t: Double) -> TransformSample {
            func mix(_ a: Double, _ b: Double) -> Double { a + (b - a) * t }
            return TransformSample(x: mix(x, to.x), y: mix(y, to.y), scaleX: mix(scaleX, to.scaleX), scaleY: mix(scaleY, to.scaleY), angleRadians: mix(angleRadians, to.angleRadians))
        }
    }

    public struct TransformPlan {
        public let samples: [TransformSample]
        public let track: String?
        public let times: [Double]?
        fileprivate let segments: LoomKeyframeSegments

        public func sample(at progress: Double) -> TransformSample? {
            segments.sample(at: progress).map { samples[$0.from].blended(samples[$0.to], $0.fraction) }
        }
    }

    static func sample(_ values: [Double], times: [Double]?, at fraction: Double) -> Double {
        guard values.count > 1 else { return values.first ?? 0 }
        let given = times?.count == values.count ? times : nil, span = Double(values.count - 1)
        func time(_ index: Int) -> Double { given?[index] ?? Double(index) / span }
        if fraction <= time(0) { return values[0] }
        guard let next = values.indices.dropFirst().first(where: { fraction <= time($0) }) else { return values[values.count - 1] }
        let start = time(next - 1), length = time(next) - start
        return values[next - 1] + (values[next] - values[next - 1]) * (length > 0 ? (fraction - start) / length : 1)
    }

    package static func limited(_ track: String, _ value: Double) -> Double {
        switch track {
        case "opacity": return min(1, max(0, value))
        case "cornerRadius": return max(0, value)
        default: return value
        }
    }

    public static func transformPlan(for k: LoomKeyframes, flippedSuperview: Bool) -> TransformPlan? {
        let present = ["x", "y", "scale", "scaleX", "scaleY", "rotation"].filter { k.values[$0] != nil }
        let counts = present.compactMap { k.values[$0]?.count }, ySign: Double = flippedSuperview ? 1 : -1
        guard let count = counts.max() else { return nil }
        let uniform = counts.allSatisfy { $0 == count }, track = present.count == 1 ? present[0] : nil
        var paced = k
        paced.times = uniform ? k.times(for: count) : nil
        let segments = LoomKeyframeSegments(count: count, in: paced, named: track)
        func value(_ track: String, _ i: Int, _ fallback: Double) -> Double {
            guard let values = k.values[track] else { return fallback }
            return uniform ? values[i] : sample(values, times: k.times(for: values.count), at: segments.keys[i])
        }
        let samples = (0..<count).map { i in
            let scale = value("scale", i, 1)
            return TransformSample(x: value("x", i, 0), y: value("y", i, 0) * ySign, scaleX: scale * value("scaleX", i, 1),
                                   scaleY: scale * value("scaleY", i, 1), angleRadians: value("rotation", i, 0) * .pi / 180 * ySign)
        }
        return TransformPlan(samples: samples, track: track, times: paced.times, segments: segments)
    }

    public static func maskYSign(flippedSuperview: Bool, down: Double) -> Double { flippedSuperview == (down < 0) ? -1 : 1 }
}
