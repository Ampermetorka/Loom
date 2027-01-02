import Foundation
import LoomCore
import LoomCoreAnimation
import LoomCoreAnimationCA

public struct LoomGlidePath {
    public let times: [CFTimeInterval], offsets: [CGFloat], content: CALayer
}

extension LoomRowPins {
    private static let hopTiming = LoomCurve.timingFunction(LoomTiming.bezier(0.5, 1.0 + 0.4 / 3.0, 1, 1))

    func apply(_ move: LoomPinLayers.Movement, to layer: CALayer, shift: CGFloat) {
        let key = "loom.rowPin.hop"
        if glide == nil {
            follower.stop(layer)
            for name in layer.animationKeys() ?? [] where name.hasPrefix("loom.rowPin.") || name == "position" || name == "position.y" {
                layer.removeAnimation(forKey: name)
            }
        }
        if let hop = move.hop {
            let animation = LoomRowMotion.slide(from: CGPoint(x: 0, y: hop.distance), duration: hop.duration, timing: Self.hopTiming)
            layer.add(animation, forKey: key)
        }
        if let glide, !move.glide.isEmpty {
            follower.follow(layer, times: move.glide.map(\.time), values: move.glide.map(\.value), base: shift, content: glide.content)
        }
        if let first = move.release.first, let transition {
            let key: String
            if let slide = rowSlide, move.release.count == 2, first.time == 0, abs(first.value - slide.distance) < 0.01 {
                key = LoomRowMotion.positionKey
                layer.add(slide.animation, forKey: key)
            } else {
                key = nextMotionKey()
                layer.removeAnimation(forKey: LoomRowMotion.positionKey)
                let start = min(0, first.time)
                let animation = LoomRowMotion.verticalKeyframes(values: move.release.map { NSValue(point: CGPoint(x: 0, y: $0.value)) },
                                                                keyTimes: move.release.map { NSNumber(value: $0.time - start) }, duration: transition.duration)
                if start < 0 { animation.beginTime = layer.convertTime(CACurrentMediaTime(), from: nil) + start * transition.duration }
                animation.timingFunction = transition.timing
                layer.add(animation, forKey: key)
            }
            if changes.departing, releaseTrack == nil { releaseTrack = (layer, key) }
        }
    }
}

extension LoomGlideFollower {
}

extension CALayer {
    static let listMoveEntrance = "loom.listMove.enter"

    func fadeInListMove(curve: LoomCurve) {
        if (animation(forKey: "appear") as? CABasicAnimation)?.keyPath == "opacity" {
            removeAnimation(forKey: "appear")
        }
        let fade = curve.animation(keyPath: "opacity", from: 0, to: opacity)
        fade.beginTime = convertTime(CACurrentMediaTime(), from: nil)
        add(fade, forKey: CALayer.listMoveEntrance)
    }
}

extension CAAnimation {
    static func fastFrames(screenRate: Int) -> LoomFrameRatePreference? {
        guard #available(macOS 12.0, *) else { return nil }
        return .fast(screenRate: Float(screenRate), lowPower: LoomFramePacing.lowPower)
    }

    func request(_ rate: LoomFrameRatePreference?) {
        if #available(macOS 12.0, *), let rate { preferredFrameRateRange = rate.range }
    }
}
