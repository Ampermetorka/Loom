public struct LoomControlKeyframeStep: Equatable {
    public var values: [String: Double]?
    public var events: [LoomKeyframeEvent] = []
}

public struct LoomControlKeyframeTimeline {
    public let keyframes: LoomKeyframes
    public let start: Double
    private let clock: LoomKeyframeClock
    private let tracks: [String: LoomKeyframeTrack]
    private var fired = 0
    private var delivered: [String: Double]?
    public private(set) var finished = false

    public init(_ k: LoomKeyframes, start: Double) {
        keyframes = k
        self.start = start
        clock = LoomKeyframeClock(k, start: start)
        tracks = k.params.mapValues { LoomKeyframeTrack($0, in: k) }
    }

    public func values(at u: Double) -> [String: Double] {
        tracks.mapValues { u > $0.keys[0] ? $0.value(at: u) : $0.values[0] }
    }

    public mutating func redeliver() {
        delivered = nil
    }

    public mutating func step(at now: Double, reduced: Bool) -> LoomControlKeyframeStep {
        let k = keyframes
        let moment = reduced ? nil : clock.sample(at: now)
        if moment?.progress == nil { finished = true }
        let u = moment?.progress ?? (k.autoreverse ? 0 : 1)
        var result = LoomControlKeyframeStep()
        if let elapsed = moment?.elapsed {
            let pass = min(elapsed, clock.duration) / clock.duration
            while fired < k.events.count, k.events[fired].at <= pass || finished {
                result.events.append(k.events[fired])
                fired += 1
            }
        } else {
            fired = k.events.count
        }
        if !k.params.isEmpty {
            let values = values(at: u)
            if values != delivered {
                delivered = values
                result.values = values
            }
        }
        return result
    }
}
