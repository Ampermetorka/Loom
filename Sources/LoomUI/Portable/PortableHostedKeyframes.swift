#if LOOM_PORTABLE
import Foundation
import LoomApp; import LoomCore
import LoomNavigation

public enum LoomHostedKeyframes {
    fileprivate static func play(_ track: LoomLayerTrack, _ values: [LoomRunValue], on layer: SimpleLayer, key: String, at now: Double = LoomHostMotion.now(), completion: (() -> Void)? = nil) {
        let segments = LoomKeyframeSegments(count: values.count, in: LoomKeyframes(values: [:], times: track.times, duration: track.duration, curves: track.curves))
        let warp = track.whole.map(LoomTimingCurve.init)
        var run = LoomLayerRun(track.path, values: values, begin: (track.since ?? now) + track.delay, duration: track.duration) {
            segments.sample(at: warp?.value(at: $0) ?? $0)
        }
        (run.additive, run.discrete, run.repeats, run.offset) = (track.isAdditive, track.isDiscrete, track.repeats, track.offset)
        (run.fillsBefore, run.fillsAfter, run.removes) = (track.fillsBefore, track.fillsAfter, !track.stays)
        if let completion { run.completion = { _ in completion() } }
        LoomLayerRuns.of(layer).add(run, forKey: track.key(key))
    }

    @discardableResult
    public static func run(_ value: Value, on layer: SimpleLayer, key: String, color: ((Double) -> LoomColor)? = nil, completion: (() -> Void)? = nil) -> Bool {
        let gradient = layer as? LoomGradientLayer
        let tracks = LoomLayerTrack.read(value, colors: gradient?.colors?.count, isShape: layer is LoomShapeLayer, isGradient: gradient != nil, mixesColor: color != nil).tracks
        for track in tracks {
            if track.path == "endPoint", case let .point(end)? = track.values.last { gradient?.endPoint = end }
            if track.path == "locations", case let .numbers(stops)? = track.values.last { gradient?.locations = stops.map { NSNumber(value: $0) } }
        }
        let now = LoomHostMotion.now()
        for (index, track) in tracks.enumerated() {
            let values = track.values.map { value -> LoomRunValue in
                if track.isColor, let color, case let .number(part) = value { .plain(.color(color(part))) } else { .plain(value) }
            }
            play(track, values, on: layer, key: key, at: now, completion: index == tracks.count - 1 ? completion : nil)
        }
        return !tracks.isEmpty
    }
}

public extension LoomHostedKeyframes {
    static func transition(_ spec: LoomRecord, on layer: SimpleLayer, key: String) {
        guard let track = LoomLayerTrack.read(.record(spec), isContents: true).tracks.first else { return }
        let still = LoomLayerRaster.snapshot(layer)
        play(track, [0, 1].map { .fade(LoomLayerFade(image: still?.image, frame: still?.frame ?? .null, part: $0)) }, on: layer, key: key)
    }

    static func sequence(_ spec: LoomRecord, frames: [LoomPixelImage], on layer: SimpleLayer, key: String) {
        layer.removeAnimation(forKey: key)
        guard !frames.isEmpty else { layer.contents = nil; return }
        let (shown, tracks) = LoomLayerTrack.read(.record(spec), isContents: true, pictures: frames.count)
        layer.contents = frames[shown]
        for track in tracks { play(track, frames.map { .image($0) }, on: layer, key: key) }
    }
}

extension LoomNativeMotion {
    private static let exitEnd = "loom.retired"

    private static func isFlipped(_ view: LoomHostView) -> Bool { view.superview?.isFlipped ?? true }

    func appear(_ view: LoomHostView, level: Double?, springPivot: () -> CGPoint?) {
        guard let layer = view.layer else { return }
        for (key, track) in tracks(size: layer.bounds.size, anchor: layer.anchorPoint, flipped: Self.isFlipped(view), from: LoomTransform3D(affine: layer.affineTransform), opacity: level ?? Double(layer.opacity), springPivot: springPivot) {
            LoomHostedKeyframes.play(track, track.values.map { .plain($0) }, on: layer, key: key)
        }
    }

    func leave(_ view: LoomHostView, completion: @escaping () -> Void) {
        guard let layer = view.layer else { return completion() }
        let tracks = tracks(leaves: true, isEntering: Self.appearKeys.contains(where: LoomLayerRuns.of(layer).keys.contains), size: layer.bounds.size, anchor: layer.anchorPoint, flipped: Self.isFlipped(view), from: LoomTransform3D(affine: layer.affineTransform), opacity: Double(layer.opacity))
        guard let duration = tracks.map(\.track.duration).max() else { return completion() }
        for key in Self.appearKeys { layer.removeAnimation(forKey: key) }
        for (key, track) in tracks { LoomHostedKeyframes.play(track, track.values.map { .plain($0) }, on: layer, key: key) }
        var end = LoomLayerRun(LoomRunProperty.expiry, values: [], begin: LoomHostMotion.now(), duration: duration)
        end.completion = { [weak layer] _ in
            for key in Self.exitKeys { layer?.removeAnimation(forKey: key) }
            completion()
        }
        LoomLayerRuns.of(layer).add(end, forKey: Self.exitEnd)
    }

    static func move(_ view: LoomHostView, to frame: CGRect, curve: LoomCurve?) { LoomViewSlot(view).move(to: frame, curve: curve) }

    static func stay(_ view: LoomHostView) {
        if view.wantsLayer { view.layer?.removeAnimation(forKey: exitEnd) }
    }
}
#endif
