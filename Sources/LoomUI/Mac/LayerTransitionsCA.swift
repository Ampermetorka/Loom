import AppKit
import Foundation
import LoomCore
import LoomCoreAnimationCA
import LoomGeometry

enum LoomCardFlip {
    static func snapshot(_ layer: CALayer) -> CGImage? {
        let flipped = layer.contentsAreFlipped() || layer.isGeometryFlipped || layer.superlayer?.contentsAreFlipped() == true
        return LoomRaster.image(in: layer.bounds, scale: max(1, layer.contentsScale), flipped: flipped, space: LoomRasterSpace.sRGB) { layer.render(in: $0) }
    }
}

final class LoomRippleLayer: CALayer {
    static let growDuration: CFTimeInterval = LoomRippleGeometry.growDuration
    static let fadeDuration: CFTimeInterval = LoomRippleGeometry.fadeDuration
    static let growCurve = CAMediaTimingFunction(
        controlPoints: Float(LoomRippleGeometry.growControlPoints.0),
        Float(LoomRippleGeometry.growControlPoints.1),
        Float(LoomRippleGeometry.growControlPoints.2),
        Float(LoomRippleGeometry.growControlPoints.3)
    )

    let wave = CAShapeLayer()

    override func action(forKey event: String) -> CAAction? { nil }

    static func radius(from point: CGPoint, in bounds: CGRect) -> CGFloat {
        LoomRippleGeometry.radius(from: LoomPoint(point), in: LoomRect(bounds))
    }

    static func grow(in host: CALayer, at point: CGPoint, color: CGColor) -> LoomRippleLayer? {
        let bounds = host.bounds
        guard let waveRect = LoomRippleGeometry.waveFrame(from: LoomPoint(point), in: LoomRect(bounds)) else { return nil }
        let ripple = LoomRippleLayer()
        LoomLayerTransaction.begin(animated: false)
        ripple.frame = bounds
        ripple.cornerRadius = host.cornerRadius
        ripple.loomCopyCornerCurve(from: host)
        ripple.maskedCorners = host.maskedCorners
        ripple.masksToBounds = true
        ripple.wave.frame = waveRect.cgRect
        ripple.wave.path = CGPath(ellipseIn: ripple.wave.bounds, transform: nil)
        ripple.wave.fillColor = color
        ripple.addSublayer(ripple.wave)
        let layers = host.sublayers ?? []
        let index = layers.firstIndex { !LoomLayerOrder.isUnderlay($0) } ?? layers.count
        host.insertSublayer(ripple, at: UInt32(index))
        (host as? LoomLayer)?.hasRipples = true
        let grow = CABasicAnimation("transform.scale", from: 0.0, to: 1.0, seconds: growDuration, curve: growCurve)
        ripple.wave.add(grow, forKey: "grow")
        LoomLayerTransaction.commit()
        return ripple
    }

    func fade() {
        LoomLayerTransaction.begin(animated: false)
        CATransaction.setCompletionBlock { [weak self] in self?.removeFromSuperlayer() }
        let fade = CABasicAnimation("opacity", from: presentation()?.opacity ?? opacity, to: 0.0, seconds: LoomRippleLayer.fadeDuration)
        opacity = 0
        add(fade, forKey: "fade")
        LoomLayerTransaction.commit()
    }
}

extension LoomView {
    func beginRipple(_ e: Element, at p: CGPoint) {
        endRipple()
        guard let ref = LoomPressFeedback.rippleColor(of: e, defaultFeedback: e.defaultFeedback),
              let color = appliedTheme.colorOrNil(ref),
              let host = rustPage?.isLive == true ? rustPage?.rippleHost(of: e) : layer(of: e) else { return }
        activeRipple = LoomRippleLayer.grow(in: host, at: host.convert(p, from: content), color: color)
        if let ripple = activeRipple, ripple.cornerRadius == 0, e.style.pathData.isEmpty, let radii = LoomCornerRadii(e.style.corners, fallback: e.style.cornerRadius) {
            let mask = CAShapeLayer()
            mask.path = radii.path(ripple.bounds)
            ripple.mask = mask
        }
    }

    func endRipple() {
        guard let ripple = activeRipple else { return }
        activeRipple = nil
        ripple.fade()
    }
}

public enum LoomLayerConceal {
    public static func hide(_ layers: [CALayer], key: String, safety: CFTimeInterval? = nil) {
        guard !layers.isEmpty else { return }
        let hide = CABasicAnimation("opacity", from: 0, to: 0)
        if let safety {
            hide.duration = safety
            hide.timingFunction = CAMediaTimingFunction(name: .linear)
            hide.fillMode = .removed
        } else {
            hide.duration = 1
            hide.isRemovedOnCompletion = false
            hide.fillMode = .both
        }
        for layer in layers { layer.add(hide, forKey: key) }
    }

    public static func show(_ layers: [CALayer], key: String) {
        for layer in layers { layer.removeAnimation(forKey: key) }
    }
}

extension LoomView {
    public static let viewportSlidePrefix = "loom.viewportSlide."

    public func slideViewport(by offset: CGFloat, duration: Double, timing: CAMediaTimingFunction) {
        guard offset != 0, let layer else { return }
        let start = CACurrentMediaTime()
        let animation = LoomRowMotion.slide(from: CGPoint(x: 0, y: offset), duration: duration, timing: timing)
        animation.beginTime = layer.convertTime(start, from: nil)
        layer.add(animation, forKey: Self.viewportSlidePrefix + String(start))
        for case let follower as LoomHost in viewportFollowers.allObjects { copyViewportSlides(to: follower) }
    }

    public func followViewportSlides(_ follower: LoomHost) {
        viewportFollowers.add(follower)
        copyViewportSlides(to: follower)
    }

    public func stopFollowingViewportSlides(_ follower: LoomHost) { viewportFollowers.remove(follower) }

    private func copyViewportSlides(to follower: LoomHost) {
        guard let source = layer, let destination = follower.hostLayer else { return }
        for key in source.animationKeys() ?? [] where key.hasPrefix(Self.viewportSlidePrefix) {
            guard destination.animation(forKey: key) == nil, let animation = source.animation(forKey: key)?.copy() as? CAAnimation else { continue }
            animation.beginTime = destination.convertTime(animation.beginTime, from: source)
            destination.add(animation, forKey: key)
        }
    }
}

public enum LoomLayerProperty: String {
    case position, bounds, transform, sublayerTransform, opacity, backgroundColor, cornerRadius
}

public extension LoomCurve {
    static func update(_ layer: CALayer, properties: [LoomLayerProperty], curve: LoomCurve?, changes: () -> Void) {
        update([(layer, properties)], curve: curve, changes: changes)
    }

    internal static func update(_ layers: [(CALayer, [LoomLayerProperty])], curve: LoomCurve?, changes: () -> Void) {
        LoomLayerTransaction.begin(animated: false)
        defer { LoomLayerTransaction.commit() }
        guard let curve, curve.duration > 0, curve.duration.isFinite else {
            changes()
            for (layer, properties) in layers {
                for property in properties { layer.removeAnimation(forKey: property.rawValue) }
            }
            return
        }
        var values: [(CALayer, String, NSObject?, NSObject?)] = []
        for (layer, properties) in layers {
            let shown = layer.presentation() ?? layer
            for property in properties {
                let key = property.rawValue
                let model = layer.value(forKey: key) as? NSObject
                values.append((layer, key, model, shown === layer ? model : shown.value(forKey: key) as? NSObject))
            }
        }
        changes()
        for (layer, key, model, from) in values {
            let to = layer.value(forKey: key) as? NSObject
            guard model != to else { continue }
            guard from != to else { layer.removeAnimation(forKey: key); continue }
            layer.add(curve.animation(keyPath: key, from: from, to: to), forKey: key)
        }
    }

    static func place(_ layer: CALayer, in frame: CGRect, curve: LoomCurve?) {
        update(layer, properties: [.position, .bounds], curve: curve) { layer.frame = frame }
    }
}

protocol LoomPlaybackHost: LoomEffectHost {
    var mediaOwnerView: LoomHost? { get }
    var presentations: [ObjectIdentifier: LoomHostedPresentation] { get }
    func presentationHost(for element: Element) -> LoomPresentationHost?
}

extension LoomPlaybackHost {
    func rehostMedia(under root: CALayer) {
        let host = mediaOwnerView, view = host?.appKitView
        var stack: [CALayer] = [root]
        while let layer = stack.popLast() {
            if let l = layer as? LoomLayer, let h = l.hosted, h.layer.superlayer === l { h.mount(in: host) }
            if let text = layer as? TextLayer { text.rehostEmoji(in: view) }
            if let sublayers = layer.sublayers { stack.append(contentsOf: sublayers) }
        }
    }

    func playbackPresentation(for layer: LoomLayer) -> CALayer? {
        guard !presentations.isEmpty, let element = layer.owner, let host = presentationHost(for: element),
              let window = hostView?.owningWindow, host.window === window else { return nil }
        return host.layer
    }

    static func attachedScrollContent(_ l: CALayer, to root: CALayer) -> CALayer? {
        LoomHostedPlayback.attachedContent(of: l, to: root, parent: { $0.superlayer }, isHidden: { $0.isHidden }, isContent: { ScrollLayer.holding($0) != nil })
    }
}
