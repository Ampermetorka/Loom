import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

package struct LoomFollowStamp {
    package static let none = LoomFollowStamp(serial: 0, at: 0)

    package let serial: UInt64
    package let at: CFTimeInterval

    package var isLate: Bool { CACurrentMediaTime() - at > LoomNativeFollow.lateAge }
}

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

    package func note(_ layer: CALayer) {
        guard active else { return }
        dirty.insert(ObjectIdentifier(layer))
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
    private static var serial: UInt64 = 0
    package static let keyPrefix = "loom.follow."
    package static let transformPaths: Set<String> = ["transform", "transform.translation.x", "transform.translation.y", "transform.scale", "transform.scale.x", "transform.scale.y"]
    static let rotationPaths: Set<String> = ["transform.rotation.z", "transform.rotation"]
    package static let nativeMotionPaths: Set<String> = transformPaths.union(rotationPaths).union([LoomBlur.keyPath])
    package static let layerPaths: Set<String> = nativeMotionPaths.union(["opacity"])
    package static let none: Set<String> = []
    package static let matchedPositionKey = "loom.matched.position"
    package static let matchedSizeKey = "loom.matched.size"
    static let lateAge: CFTimeInterval = 0.02

    package static func stamp() -> LoomFollowStamp {
        serial &+= 1
        return LoomFollowStamp(serial: serial, at: CACurrentMediaTime())
    }

    package static func now() -> CFTimeInterval { CACurrentMediaTime() }

    package static func isFollowable(_ animation: CAAnimation, paths: Set<String>, repeating: Bool = false) -> Bool {
        if let group = animation as? CAAnimationGroup { return group.animations?.contains { isFollowable($0, paths: paths, repeating: repeating) } ?? false }
        guard let property = animation as? CAPropertyAnimation, let path = property.keyPath, paths.contains(path) else { return false }
        return LoomFollowRule.follows(repeats: animation.repeatCount, stays: !animation.isRemovedOnCompletion, own: repeating)
    }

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
        let start = stamp()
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

    private static func retimed(_ converted: CAAnimation, original: CAAnimation, source: CALayer, target: CALayer, stamp: LoomFollowStamp) -> CAAnimation {
        converted.delegate = nil
        if original.beginTime != 0 {
            converted.beginTime = target.convertTime(source.convertTime(original.beginTime, to: nil), from: nil)
        } else if stamp.isLate {
            converted.beginTime = target.convertTime(stamp.at, from: nil)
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
