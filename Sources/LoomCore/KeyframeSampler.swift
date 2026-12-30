import CLoomBridge
import Foundation

public struct LoomKeyframeSegments: Equatable {
    public let keys: [Double]
    private let curves: [Float]
    private let ordered: Bool

    public static func == (a: Self, b: Self) -> Bool { a.keys == b.keys && a.curves == b.curves }

    public init(count: Int, in k: LoomKeyframes, named name: String? = nil) {
        let supplied = k.times(for: count)
        var times = supplied ?? [Double](repeating: 0, count: max(0, count))
        curves = LoomSegmentCurves(k).selected(for: name).flatMap { timing -> [Float] in
            let c = LoomTimingCurve(timing)
            return [Float(c.x1), Float(c.y1), Float(c.x2), Float(c.y2)]
        }
        ordered = loom_sampling_keys(&times, times.count, supplied != nil)
        keys = times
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
        guard var frames = values["blur"], !frames.isEmpty else { return nil }
        loom_sampling_played(&frames, frames.count, maximumBlur)
        return frames
    }
}

public struct LoomKeyframeClock {
    private let clock: LoomSamplingClock
    public var duration: Double { clock.duration }

    public init(_ k: LoomKeyframes, start: Double) {
        clock = loom_sampling_clock(start, k.duration, k.offset, k.repeatCount, k.autoreverse)
    }

    package func sample(at now: Double) -> (progress: Double?, elapsed: Double) {
        let time = loom_sampling_progress(clock, now)
        return (time.progress.sampled, time.elapsed)
    }

    public func elapsed(at now: Double) -> Double { loom_sampling_progress(clock, now).elapsed }
    public func progress(at now: Double) -> Double? { loom_sampling_progress(clock, now).progress.sampled }
}

private extension Double {
    var sampled: Double? { isNaN ? nil : self }
}
