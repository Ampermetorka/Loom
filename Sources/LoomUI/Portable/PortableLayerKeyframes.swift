#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomNavigation

public typealias LoomLayerPlaybackTarget = LoomKeyframePlaybackTarget<SimpleLayer>

final class LoomWindowCurves {
    let end: Double
    let tracks: [(UInt64, UInt8)]
    deinit { for (place, _) in tracks { LoomHostMotion.timeline.remove(place) } }

    init?(_ poses: [LoomLayerKeyframes.Pose], _ times: [Double], _ start: Double, _ timing: LoomAnimationTiming, inset: [(CGFloat, CGFloat, CGFloat, CGFloat)] = []) {
        end = start + timing.duration
        guard timing.duration > 0, timing.duration.isFinite, timing.delay == 0 else { return nil }
        let sx = poses.map { Double($0.scale.width) }, sy = poses.map { Double($0.scale.height) }
        let channels: [(UInt8, [Double])] = [
            (0, poses.map { Double($0.offset.x) }), (1, poses.map { Double($0.offset.y) }), (2, poses.compactMap(\.opacity)),
            (sx == sy ? 5 : 7, sx), (8, sx == sy ? [] : sy), (6, poses.compactMap(\.cornerRadius)),
            (9, inset.map { Double($0.0) }), (10, inset.map { Double($0.1) }),
            (11, inset.map { Double($0.2) }), (12, inset.map { Double($0.3) })
        ]
        for (kind, values) in channels where !values.isEmpty && values.allSatisfy({ $0 == values[0] }) {
            if kind != 2 && kind != 6 && values[0] != ([5, 7, 8].contains(kind) ? 1 : 0) { return nil }
        }
        tracks = LoomHostMotion.timeline.start(channels, times: times, at: start, timing)
        if tracks.isEmpty { return nil }
    }
}

final class LoomLayerKeyframes: LoomHostMotionPlayer, LoomPlayedLayer {
    struct Pose: Equatable {
        var opacity: Double?, offset = CGPoint.zero
        var scale = CGSize(width: 1, height: 1), cornerRadius: Double?
    }

    private(set) var window: LoomWindowCurves?
    var isTracked: Bool { window != nil }
    weak var layer: SimpleLayer?
    var movesIn: LoomHostWindow? { layer?.movesIn }
    private(set) var pose = Pose(), moves: Bool
    var isOver: Bool { sample == nil && place == nil }
    private var sample: ((Double) -> (pose: Pose, ended: Bool))?, place: UInt64?
    private var mask: (layer: SimpleLayer, rest: LoomKeyframeMask)?
    private let holdsLastFrame: Bool, completesWhenCut: Bool
    let transitionEnd: Double?
    private var completion: ((Bool) -> Void)?
    private let changed: () -> Void, ended: () -> Void

    init(_ frames: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, on layer: SimpleLayer, completion: (() -> Void)?, changed: @escaping () -> Void, ended: @escaping () -> Void) {
        let frames = LoomMotionLimits(duration: options.maximumDuration, repeats: options.maximumRepeats).limited(frames)
        let now = LoomHostMotion.now(), start = (frames.since ?? now) + frames.delay, duration = max(0.001, frames.duration)
        let size = layer.bounds.size, hasMask = frames.hasMask, flip = hasMask && layer.hasFlippedSublayers
        let plan = hasMask && layer.mask == nil ? LoomKeyframeMaskPlan(frames, bounds: CGRect(origin: .zero, size: size), ySign: flip ? -1 : 1, limit: LoomKeyframes.farthest) : nil
        let transform = LoomKeyframeMirrorSampling.transformPlan(for: frames, flippedSuperview: true), opacity = Double(layer.opacity)
        func track(_ name: String) -> [Double] { frames.values[name].map { $0.map { $0.isFinite ? LoomKeyframeMirrorSampling.limited(name, $0) : $0 } } ?? [] }
        let alpha = track("opacity"), radius = track("cornerRadius")
        transitionEnd = frames.repeatCount == 0 && !frames.autoreverse ? start - frames.offset + duration : nil
        moves = frames.values.keys.contains { $0 != "opacity" }
        (holdsLastFrame, completesWhenCut) = (options.holdsLastFrame, options.completesWhenCut)
        (self.completion, self.changed, self.ended) = (completion.map { done in { _ in done() } }, changed, ended)
        if transitionEnd != nil, frames.since == nil, start >= LoomHostMotion.latest, frames.delay == 0, frames.offset == 0, !frames.maskInverted,
           frames.timing == .named("linear"), frames.curves == nil, frames.trackCurves.isEmpty, !hasMask || plan != nil,
           let n = frames.values.values.first?.count, (2...LoomKeyframes.maxFrames).contains(n), frames.values.allSatisfy({
               ["x", "y", "opacity", "scale", "scaleX", "scaleY", "cornerRadius", "maskWidth", "maskHeight", "maskX", "maskY"].contains($0.key)
                   && $0.value.count == n && $0.value.allSatisfy(\.isFinite)
           }) {
            let times = frames.times ?? (0..<n).map { Double($0) / Double(n - 1) }
            if times.count == n, times.first == 0, times.last == 1, zip(times, times.dropFirst()).allSatisfy(<) {
                let inset = plan.map { plan in times.map {
                    let r = plan.shown(at: $0).rect, bottom = size.height - r.maxY
                    return (r.minX, flip ? bottom : r.minY, size.width - r.maxX, flip ? r.minY : bottom)
                } }
                let poses = times.indices.map { i -> Pose in
                    let t = transform?.samples[i], bounded = { (value: Double?, rest: Double) in LoomKeyframes.bounded(value ?? rest, else: rest) }
                    return Pose(opacity: alpha.isEmpty ? nil : alpha[i] * opacity, offset: CGPoint(x: bounded(t?.x, 0), y: bounded(t?.y, 0)),
                                scale: CGSize(width: bounded(t?.scaleX, 1), height: bounded(t?.scaleY, 1)), cornerRadius: radius.isEmpty ? nil : LoomKeyframes.bounded(radius[i]))
                }
                window = LoomWindowCurves(poses, times, start, .named("linear", duration), inset: inset ?? [])
                if window != nil { pose = poses[0] }
            }
        }
        if let plan {
            let clip = SimpleLayer()
            clip.name = LoomKeyframeMirrorSampling.maskName
            clip.cornerCurve = plan.isContinuous(on: layer.cornerCurve == .continuous) ? .continuous : .circular
            (clip.backgroundColor, clip.borderWidth) = (plan.inverted ? nil : .black, CGFloat(plan.ring))
            if window != nil { clip.show(plan.shown(at: 0)) }
            mask = (clip, plan.shown())
        }
        if let window {
            sample = { [pose, clip = mask?.layer, tracks = window.tracks, finish = window.end] time in
                var shown = pose, left = 0.0, top = 0.0, right = 0.0, bottom = 0.0
                for (place, kind) in tracks {
                    let value = LoomHostMotion.timeline[place]
                    switch kind {
                    case 0: shown.offset.x = value.positionX
                    case 1: shown.offset.y = value.positionY
                    case 2: shown.opacity = value.opacity
                    case 5: shown.scale = CGSize(width: value.positionX, height: value.positionX)
                    case 6: shown.cornerRadius = value.positionX
                    case 7: shown.scale.width = value.positionX
                    case 8: shown.scale.height = value.positionX
                    case 9: left = value.positionX
                    case 10: top = value.positionX
                    case 11: right = value.positionX
                    case 12: bottom = value.positionX
                    default: break
                    }
                }
                clip?.frame = CGRect(x: left, y: flip ? bottom : top, width: max(0, size.width - right - left), height: max(0, size.height - bottom - top))
                return (shown, time >= finish)
            }
        } else {
            let id = LoomHostMotion.timeline.run(), end = options.holdsLastFrame && frames.autoreverse ? 0.0 : 1.0
            let numbers = [now, start, duration, frames.offset, Double(frames.repeatCount), end, opacity, Double(size.width), Double(size.height)].map(\.bitPattern)
            var words = [6, numbers[0], id] + numbers[1...] + [frames.autoreverse ? 1 : 0]
            func add(_ values: [Double], _ times: [Double]?, _ name: String?) {
                words += [UInt64(values.count)] + values.map(\.bitPattern)
                guard !values.isEmpty else { return }
                let curves = frames.timings(for: name), times = times ?? []
                words += [UInt64(times.count)] + times.map(\.bitPattern) + [UInt64(curves.count)]
                for curve in curves { words.append(curve.points) }
            }
            for part in [\.x, \.y, \.scaleX, \.scaleY] as [KeyPath<LoomKeyframeMirrorSampling.TransformSample, Double>] {
                add(transform?.samples.map { $0[keyPath: part] } ?? [], transform?.times, transform?.track)
            }
            for (name, values) in [("opacity", alpha), ("cornerRadius", radius)] + ["maskX", "maskY", "maskWidth", "maskHeight", "maskRadius"].map({ ($0, plan?.samples[$0]?.values ?? []) }) {
                add(values, frames.times(for: values.count), name)
            }
            LoomHostMotion.timeline.play(words, id, on: self) { [weak self] in if $0 { self?.finish() } }
        }
        if let mask { layer.mask = mask.layer }
    }

    init(for duration: Double, holds: Bool, _ look: @escaping (_ elapsed: Double) -> Pose, completion: ((Bool) -> Void)?, changed: @escaping () -> Void, ended: @escaping () -> Void) {
        let start = LoomHostMotion.now()
        let sample = { (_: Double) in
            let elapsed = LoomHostMotion.now() - start
            return (look(min(duration, max(0, elapsed))), elapsed >= duration)
        }
        (moves, holdsLastFrame, completesWhenCut, transitionEnd) = (true, holds, true, start + duration)
        (self.completion, self.changed, self.ended) = (completion, changed, ended)
        self.sample = sample
        pose = sample(start).0
    }

    package var room: Int { 20 }

    package func show(_ words: ArraySlice<UInt64>) {
        let n = words.suffix(11).map { Double(bitPattern: $0) }
        place = words[words.startIndex + 1] & 0xffff == 0 ? nil : words.first
        mask?.layer.show(LoomKeyframeMask(rect: CGRect(x: n[6], y: n[7], width: n[8], height: n[9]), radius: n[10]))
        show(Pose(opacity: n[4].isNaN ? nil : n[4], offset: CGPoint(x: n[0], y: n[1]), scale: CGSize(width: n[2], height: n[3]), cornerRadius: n[5].isNaN ? nil : n[5]))
    }

    private func show(_ next: Pose) {
        guard next != pose else { return }
        pose = next
        if isTracked { layer?.bump() } else { changed() }
    }

    func leaveIfGone() { if layer == nil, completion == nil { stop() } }

    func advance(to time: TimeInterval) -> Bool {
        guard let sample, layer != nil || completion != nil else { return place != nil }
        let next = sample(time)
        show(next.pose)
        if next.ended { finish() }
        return !next.ended
    }

    private func finish() {
        (moves, sample, window) = (false, nil, nil)
        if !holdsLastFrame { ended() }
        takeCompletion()?(true)
    }

    private func stop() { if let place { LoomHostMotion.timeline.change([4, LoomHostMotion.now().bitPattern, place, .max]) } }

    var isUnattended: Bool { transitionEnd != nil && !holdsLastFrame && completion == nil }

    private func takeCompletion() -> ((Bool) -> Void)? { defer { completion = nil }; return completion }
    func cut() {
        LoomHostMotion.stop(self)
        stop()
        if let done = takeCompletion(), completesWhenCut { done(false) }
    }

    func restMask() {
        if let mask { mask.layer.show(mask.rest) }
        mask = nil
    }
}

extension SimpleLayer: LoomKeyframeTarget {
    package var windowRuns: [(UInt64, UInt8)] { runs == nil ? [] : windowFrames.filter { $0.1 != 6 } }
    package var windowFrames: [(UInt64, UInt8)] {
        guard (self as? LoomViewLayer)?.press == nil, (self as? LoomViewLayer)?.slotPose == nil, affineTransform.isIdentity,
              !isConcealed, !isBackfaceHidden, shownContent == nil else { return [] }
        if let runs { return keyframes == nil && runs.isTracked ? runs.tracks : [] }
        return keyframes?.window?.tracks ?? []
    }

    public func applyKeyframes(_ frames: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) {
        play { LoomLayerKeyframes(frames, options, on: self, completion: completion, changed: $0, ended: $1) }
    }

    func play(for duration: Double, holds: Bool, _ look: @escaping (_ elapsed: Double) -> LoomLayerKeyframes.Pose, completion: ((Bool) -> Void)? = nil) {
        play { LoomLayerKeyframes(for: duration, holds: holds, look, completion: completion, changed: $0, ended: $1) }
    }

    private func play(_ make: (_ changed: @escaping () -> Void, _ ended: @escaping () -> Void) -> LoomLayerKeyframes) {
        removeKeyframes()
        runs?.cover()
        let player = make({ [weak self] in self?.setNeedsDisplay() }, { [weak self] in self?.keyframes = nil; self?.setNeedsDisplay() })
        keyframes?.cut()
        (player.layer, keyframes) = (self, player)
        LoomHostMotion.play(player)
    }

    public func removeAllAnimations() {
        keyframes?.restMask()
        stopKeyframes()
        for key in ["opacity", "position"] { stopOwnMotion(forKey: key) }
        runs?.removeAll()
    }

    public func removeKeyframes() {
        if mask?.name == LoomKeyframeMirrorSampling.maskName { mask = nil }
        stopKeyframes()
    }

    private func stopKeyframes() {
        let current = keyframes
        keyframes = nil
        current?.cut()
        setNeedsDisplay()
    }
}

extension LoomHostView: LoomKeyframeTarget {
    public func applyKeyframes(_ frames: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) { layer?.applyKeyframes(frames, options, completion: completion) }
    public func removeKeyframes() { layer?.removeKeyframes() }
}
#endif
