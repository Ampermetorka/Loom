import CLoomBridge
import Foundation

public struct LoomKeyframeSegments: Equatable {
    public let keys: [Double]
    private let curves: [Float]
    private let ordered: Bool

    public static func == (a: Self, b: Self) -> Bool { a.keys == b.keys && a.curves == b.curves }

    public init(count: Int, in k: LoomKeyframes, named name: String? = nil) {
        let supplied = k.times(for: count)
        let last = Double(max(1, count - 1))
        keys = supplied ?? (0..<max(0, count)).map { Double($0) / last }
        ordered = supplied.map { zip($0, $0.dropFirst()).allSatisfy(<=) } ?? true
        curves = LoomSegmentCurves(k).selected(for: name).flatMap { timing -> [Float] in
            let c = LoomTimingCurve(timing)
            return [Float(c.x1), Float(c.y1), Float(c.x2), Float(c.y2)]
        }
    }

    public func sample(at progress: Double) -> (from: Int, to: Int, fraction: Double)? {
        guard !keys.isEmpty else { return nil }
        let part = sample([], progress)
        return (part.from, part.to, part.fraction)
    }

    fileprivate func sample(_ values: [Double], _ progress: Double) -> LoomSamplingPart {
        loom_sampling_part(keys, keys.count, ordered, curves, curves.count, values, values.count, progress)
    }
}

public struct LoomKeyframeTrack {
    public var keys: [Double] { segments.keys }
    public let values: [Double]
    private let segments: LoomKeyframeSegments

    public init(_ values: [Double], in k: LoomKeyframes, named name: String? = nil) {
        self.values = values
        segments = LoomKeyframeSegments(count: values.count, in: k, named: name)
    }

    public func value(at progress: Double) -> Double {
        segments.sample(values, progress).value
    }
}

extension LoomKeyframes {
    public func times(for count: Int) -> [Double]? { times?.count == count ? times : nil }

    package func playedBlur(maximumBlur: Double) -> [Double]? {
        guard let frames = values["blur"], !frames.isEmpty else { return nil }
        return frames.map { min(maximumBlur, max(0, $0)) }
    }
}

public struct LoomKeyframeClock {
    private let start: Double, offset: Double, cycle: Double, total: Double
    public let duration: Double

    public init(_ k: LoomKeyframes, start: Double) {
        let duration = max(0.001, k.duration), cycle = duration * (k.autoreverse ? 2 : 1)
        let repeats: Float = k.repeatCount >= 1 ? k.repeatCount : 1
        (self.start, self.duration, offset, self.cycle, total) = (start, duration, k.offset, cycle, repeats == .infinity ? .infinity : cycle * Double(repeats))
    }

    package func sample(at now: Double) -> (progress: Double?, elapsed: Double) { (progress(at: now), now - start + offset) }

    public func progress(at now: Double) -> Double? {
        let elapsed = now - start + offset
        guard elapsed < total else { return nil }
        guard elapsed > 0 else { return 0 }
        let phase = (cycle == 1 ? elapsed - elapsed.rounded(.towardZero) : elapsed < cycle ? elapsed : elapsed.truncatingRemainder(dividingBy: cycle)) / duration
        return phase > 1 ? 2 - phase : phase
    }
}
