import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

package struct LoomFollowTarget {
    package let layer: CALayer
    package let space: CALayer

    package init(layer: CALayer, space: CALayer) {
        self.layer = layer
        self.space = space
    }
}

package final class LoomFollowTargets {
    private let tracked = NSHashTable<CALayer>.weakObjects()

    package init() {}

    package func contains(_ layer: CALayer) -> Bool { tracked.contains(layer) }

    package func apply(_ animation: CAAnimation?, key: String, to layer: CALayer) {
        guard let animation else {
            release(layer)
            return
        }
        tracked.add(layer)
        for old in layer.animationKeys() ?? [] where old.hasPrefix(LoomNativeFollow.keyPrefix) && old != key {
            layer.removeAnimation(forKey: old)
        }
        if layer.animation(forKey: key) == nil { layer.add(animation, forKey: key) }
    }

    package func followFade(of place: CALayer?, below roots: [CALayer?], on view: LoomFollowingView, _ opacity: LoomFollowedOpacity) {
        guard let target = view.layer else { return }
        var parent = place?.superlayer, levels = LoomFollowedLevels(), fade: (CALayer, CAAnimation)?
        while let layer = parent, !roots.contains(where: { $0 === layer }) {
            let track = layer.animation(forKey: "opacity").flatMap { $0.repeatCount <= 1 ? $0 : nil }
            if levels.add(layer.opacity, moves: track != nil), let track { fade = (layer, track) }
            parent = layer.superlayer
        }
        guard let (source, track) = fade else { return release(target) }
        opacity.apply(levels.rest, to: view)
        let animation = LoomNativeFollow.opacityMirror(track, from: source, to: target, factor: levels.still)
        apply(animation, key: LoomNativeFollow.keyPrefix + "opacity.\(levels.still)", to: target)
    }

    package func release(_ layer: CALayer) {
        guard tracked.contains(layer) else { return }
        tracked.remove(layer)
        for key in layer.animationKeys() ?? [] where key.hasPrefix(LoomNativeFollow.keyPrefix) {
            layer.removeAnimation(forKey: key)
        }
    }
}

package protocol LoomFollowingView: AnyObject {
    var layer: CALayer? { get }
}

package final class LoomFollowedOpacity {
    private let values = NSMapTable<AnyObject, NSNumber>(keyOptions: .weakMemory, valueOptions: .strongMemory)

    package init() {}

    package func apply(_ value: Float, to view: LoomFollowingView) {
        guard let layer = view.layer else { return }
        var previous = values.object(forKey: view)?.floatValue
        Self.apply(value, to: layer, previous: &previous)
        if let previous { values.setObject(NSNumber(value: previous), forKey: view) } else { values.removeObject(forKey: view) }
    }

    package func reset(_ view: LoomFollowingView) {
        guard values.object(forKey: view) != nil else { return }
        apply(1, to: view)
        forget(view)
    }

    package func forget(_ view: LoomFollowingView) { values.removeObject(forKey: view) }

    package static func apply(_ value: Float, to layer: CALayer, previous: inout Float?) {
        guard let next = LoomOpacityFollow.next(value, shown: layer.opacity, held: &previous) else { return }
        LoomLayerTransaction.begin(animated: false)
        layer.opacity = next
        LoomLayerTransaction.commit()
    }
}

package struct LoomFollowScale {
    private var transform = LoomTransform3D.identity

    package init() {}

    package mutating func add(x: CGFloat, y: CGFloat, geometry: LoomFollowGeometry) {
        transform = transform.concatenating(geometry.scaled(x: x, y: y))
    }

    package func apply(to layer: CALayer) {
        let scaled = CATransform3D(transform)
        guard !CATransform3DEqualToTransform(layer.transform, scaled) else { return }
        LoomLayerTransaction.begin(animated: false)
        layer.transform = scaled
        LoomLayerTransaction.commit()
    }
}

package final class LoomFollowHub {
    package init() {}

    package var active = false
    package var tracksStamps = true
    package var dirty = Set<ObjectIdentifier>()
    package var pending = Set<ObjectIdentifier>()
    package var walks = 0
    package var dirtyWalks = 0

    package var hasWork: Bool { !dirty.isEmpty || !pending.isEmpty }

    package func deactivate() {
        active = false
        dirty.removeAll()
        pending.removeAll()
    }
}

extension LoomFollowGeometry {
    package init?(source: CALayer, target: LoomFollowTarget) {
        guard let from = source.superlayer else { return nil }
        let space = target.space
        let origin = space.convert(CGPoint.zero, from: from)
        let x = space.convert(CGPoint(x: 1, y: 0), from: from)
        let y = space.convert(CGPoint(x: 0, y: 1), from: from)
        let center = space.convert(source.position, from: from)
        self.init(origin: origin, unitX: x, unitY: y, source: center, follower: target.layer.position)
    }
}

package enum LoomNativeFollow {
    package static let keyPrefix = "loom.follow."
    package static let matchedPositionKey = "loom.matched.position"
    package static let matchedSizeKey = "loom.matched.size"
    static let lateAge: CFTimeInterval = 0.02

    package static func now() -> CFTimeInterval { CACurrentMediaTime() }

    package static let clipMaskName = "loom.clip"

    package static func followPress(_ key: String, from source: CALayer, on target: LoomFollowTarget, mirrorKey: String) {
        guard let basic = source.animation(forKey: key) as? CABasicAnimation, basic.keyPath == "transform.scale",
              let from = (basic.fromValue as? NSNumber).map({ CGFloat($0.doubleValue) }), let to = (basic.toValue as? NSNumber).map({ CGFloat($0.doubleValue) }),
              let geometry = LoomFollowGeometry(source: source, target: target), let copy = basic.copy() as? CABasicAnimation else { return }
        copy.keyPath = "transform"
        copy.fromValue = NSValue(caTransform3D: CATransform3D(geometry.scaled(x: from, y: from)))
        copy.toValue = NSValue(caTransform3D: CATransform3D(geometry.scaled(x: to, y: to)))
        copy.byValue = nil
        copy.isAdditive = true
        copy.delegate = nil
        target.layer.add(copy, forKey: mirrorKey)
    }

    package static func opacityMirror(_ animation: CAAnimation, from source: CALayer, to target: CALayer, factor: Float) -> CAAnimation? {
        guard source.superlayer != nil else { return nil }
        let start = now()
        if let group = animation as? CAAnimationGroup {
            for child in (group.animations ?? []).reversed() {
                guard let converted = opacity(child, source: source, factor: factor),
                      let wrapper = group.copy() as? CAAnimationGroup else { continue }
                wrapper.animations = [converted]
                return retimed(wrapper, original: group, source: source, target: target, stamp: start)
            }
            return nil
        }
        guard let converted = opacity(animation, source: source, factor: factor) else { return nil }
        return retimed(converted, original: animation, source: source, target: target, stamp: start)
    }

    private static func retimed(_ converted: CAAnimation, original: CAAnimation, source: CALayer, target: CALayer, stamp: CFTimeInterval) -> CAAnimation {
        converted.delegate = nil
        if original.beginTime != 0 {
            converted.beginTime = target.convertTime(source.convertTime(original.beginTime, to: nil), from: nil)
        } else if now() - stamp > lateAge {
            converted.beginTime = target.convertTime(stamp, from: nil)
        }
        return converted
    }

    private static func number(_ value: Any?) -> Double? { (value as? NSNumber)?.doubleValue }

    private static func opacity(_ animation: CAAnimation, source: CALayer, factor: Float) -> CAAnimation? {
        guard let property = animation as? CAPropertyAnimation, property.keyPath == "opacity",
              let copy = property.copy() as? CAPropertyAnimation else { return nil }
        if let basic = copy as? CABasicAnimation {
            guard let from = number(basic.fromValue) else { return nil }
            basic.fromValue = NSNumber(value: Float(from) * factor)
            basic.toValue = NSNumber(value: Float(number(basic.toValue) ?? Double(source.opacity)) * factor)
            basic.byValue = nil
        } else if let keyframes = copy as? CAKeyframeAnimation {
            keyframes.values = keyframes.values?.map { NSNumber(value: Float(number($0) ?? 1) * factor) }
        } else {
            return nil
        }
        return copy
    }
}
