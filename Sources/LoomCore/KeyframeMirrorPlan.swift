public struct LoomKeyframeMirrorPlan {
    public enum Property: String {
        case transform, opacity, cornerRadius, blur

        public var key: String { LoomKeyframeMirrorSampling.keyPrefix + rawValue }
    }

    public enum Samples: Equatable {
        case numbers([Double])
        case transforms([LoomKeyframeMirrorSampling.TransformSample])
    }

    public struct Track: Equatable {
        public let property: Property
        public let samples: Samples
        public let curveTrack: String?
        public let times: [Double]?
    }

    public let tracks: [Track]
    public let frames: LoomKeyframes
    public let begin: (since: Double?, delay: Double)?

    public init(_ k: LoomKeyframes, flippedSuperview: Bool, modelOpacity: Double, _ options: LoomKeyframeMirrorOptions) {
        func track(_ property: Property, _ values: [Double]?) -> Track? {
            values.map { Track(property: property, samples: .numbers($0), curveTrack: property.rawValue, times: k.times(for: $0.count)) }
        }
        func limited(_ property: Property) -> [Double]? { k.values[property.rawValue]?.map { LoomKeyframeMirrorSampling.limited(property.rawValue, $0) } }
        tracks = [
            LoomKeyframeMirrorSampling.transformPlan(for: k, flippedSuperview: flippedSuperview).map {
                Track(property: .transform, samples: .transforms($0.samples), curveTrack: $0.track, times: $0.times)
            },
            track(.opacity, limited(.opacity)?.map { $0 * modelOpacity }),
            track(.cornerRadius, limited(.cornerRadius)),
            track(.blur, options.maximumBlur > 0 ? k.playedBlur(maximumBlur: options.maximumBlur) : nil),
        ].compactMap { $0 }
        frames = LoomMotionLimits(duration: options.maximumDuration, repeats: options.maximumRepeats).limited(k)
        begin = k.delay > 0 || k.since != nil ? (k.since, frames.delay) : nil
    }
}
