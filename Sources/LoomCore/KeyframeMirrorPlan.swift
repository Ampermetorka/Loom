public struct LoomKeyframeMirrorPlan: Equatable {
    public enum Property: String {
        case transform
        case opacity
        case cornerRadius
        case blur

        public var key: String { LoomKeyframeMirrorSampling.keyPrefix + rawValue }
    }

    public enum Samples: Equatable {
        case numbers([Double])
        case transforms([LoomKeyframeMirrorSampling.TransformSample])

        public var count: Int {
            switch self {
            case let .numbers(values): return values.count
            case let .transforms(values): return values.count
            }
        }
    }

    public struct Track: Equatable {
        public let property: Property
        public let samples: Samples
        public let curveTrack: String?
        public let times: [Double]?
    }

    public struct Begin: Equatable {
        public let since: Double?
        public let delay: Double
    }

    public let tracks: [Track]
    public let duration: Double
    public let repeatCount: Float
    public let autoreverses: Bool
    public let holds: Bool
    public let begin: Begin?

    public init(_ k: LoomKeyframes, flippedSuperview: Bool, modelOpacity: Double, _ options: LoomKeyframeMirrorOptions) {
        func track(_ property: Property, _ values: [Double]) -> Track {
            Track(property: property, samples: .numbers(values), curveTrack: property.rawValue, times: k.times(for: values.count))
        }
        var tracks: [Track] = []
        if let plan = LoomKeyframeMirrorSampling.transformPlan(for: k, flippedSuperview: flippedSuperview) {
            tracks.append(Track(property: .transform, samples: .transforms(plan.samples), curveTrack: plan.track, times: plan.times))
        }
        if let values = k.values["opacity"] {
            tracks.append(track(.opacity, values.map { LoomKeyframeMirrorSampling.limited("opacity", $0) * modelOpacity }))
        }
        if let values = k.values["cornerRadius"] {
            tracks.append(track(.cornerRadius, values.map { LoomKeyframeMirrorSampling.limited("cornerRadius", $0) }))
        }
        if let values = k.playedBlur(maximumBlur: options.maximumBlur), options.maximumBlur > 0 {
            tracks.append(track(.blur, values))
        }
        self.tracks = tracks
        duration = LoomKeyframeMirrorSampling.clampedDuration(k.duration, maximum: options.maximumDuration)
        repeatCount = LoomKeyframeMirrorSampling.clampedRepeats(k.repeatCount, maximum: options.maximumRepeats)
        autoreverses = k.autoreverse
        holds = options.holdsLastFrame
        begin = k.delay > 0 || k.since != nil ? Begin(since: k.since, delay: LoomKeyframeMirrorSampling.clampedDelay(k.delay, maximum: options.maximumDuration)) : nil
    }
}
