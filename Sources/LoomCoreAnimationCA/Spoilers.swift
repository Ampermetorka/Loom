import Foundation
import QuartzCore
import LoomCore

@objc private protocol EmitterBehaviorFactory {
    @objc(behaviorWithType:) func makeEmitterBehavior(_ type: NSString) -> NSObject?
}

public enum SpoilerDust {
    package static let hideDuration = SpoilerDustPlan.fadeDuration
    package static let revealDuration = SpoilerDustPlan.fadeDuration

    package static let speckle: CGImage? = {
        let data = SpoilerDustPlan.specklePixels()
        guard let space = CGColorSpace(name: CGColorSpace.genericGrayGamma2_2), let provider = CGDataProvider(data: Data(data) as CFData) else { return nil }
        return CGImage(width: 4, height: 4, bitsPerComponent: 8, bitsPerPixel: 16, bytesPerRow: 8, space: space, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue), provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }()

    package static func behavior(_ type: String) -> NSObject? {
        guard let cls = NSClassFromString("CAEmitterBehavior") else { return nil }
        return (cls as AnyObject).makeEmitterBehavior?(type as NSString)
    }

    public static func make() -> CAEmitterLayer {
        let cell = CAEmitterCell()
        cell.contents = speckle
        cell.contentsScale = 1.8
        cell.emissionRange = .pi * 2
        cell.lifetime = 1
        cell.scale = 0.5
        cell.velocityRange = 20
        cell.name = "dustCell"
        cell.alphaRange = 1
        cell.setValue("point", forKey: "particleType")
        cell.setValue(3.0, forKey: "mass")
        cell.setValue(2.0, forKey: "massRange")
        let layer = CAEmitterLayer()
        layer.anchorPoint = .zero
        layer.masksToBounds = true
        layer.allowsGroupOpacity = true
        layer.lifetime = 1
        layer.seed = arc4random()
        layer.emitterCells = [cell]
        if let finger = behavior("simpleAttractor"), let twinkle = behavior("valueOverLife") {
            finger.setValue("fingerAttractor", forKey: "name")
            twinkle.setValue("color.alpha", forKey: "keyPath")
            twinkle.setValue([0.0, 0, 1, 0, -1], forKey: "values")
            twinkle.setValue(true, forKey: "additive")
            layer.setValue([finger, twinkle], forKey: "emitterBehaviors")
            layer.setValue(4.0, forKeyPath: "emitterBehaviors.fingerAttractor.stiffness")
            layer.setValue(false, forKeyPath: "emitterBehaviors.fingerAttractor.enabled")
        }
        layer.emitterPosition = .zero
        layer.emitterSize = CGSize(width: 1, height: 1)
        layer.emitterShape = CAEmitterLayerEmitterShape(rawValue: "rectangles")
        return layer
    }

    public static func update(_ layer: CAEmitterLayer, rect: CGRect, color: CGColor) {
        let planned = SpoilerDustPlan.wordUpdate(for: rect)
        update(layer, rect: rect, color: color, wordRects: [planned.wordRect], birthRate: planned.birthRate)
    }

    public static func update(_ layer: CAEmitterLayer, rect: CGRect, color: CGColor, wordRects: [CGRect], birthRate: Float) {
        if layer.frame != rect { layer.frame = rect }
        layer.setValue(wordRects.map(NSValue.init(rect:)), forKey: "emitterRects")
        let attractor = SpoilerDustPlan.attractor(for: rect.size)
        if layer.value(forKey: "emitterBehaviors") != nil {
            layer.setValue(attractor.radius, forKeyPath: "emitterBehaviors.fingerAttractor.radius")
            layer.setValue(attractor.falloff, forKeyPath: "emitterBehaviors.fingerAttractor.falloff")
        }
        if let cell = layer.emitterCells?.first {
            cell.color = color
            cell.birthRate = birthRate
            layer.emitterCells = [cell]
        }
    }

    public static func freeze(_ layer: CALayer, _ frozen: Bool) {
        guard let step = SpoilerDustPlan.freezeStep(
            frozen: frozen,
            currentlyFrozen: layer.speed == 0,
            currentLocalTime: layer.convertTime(CACurrentMediaTime(), from: nil),
            currentOffset: layer.timeOffset
        ) else { return }
        switch step {
        case let .pause(speed, timeOffset):
            layer.speed = speed
            layer.timeOffset = timeOffset
        case let .resetBeforeResume(pausedOffset, speed, timeOffset, beginTime):
            layer.speed = speed
            layer.timeOffset = timeOffset
            layer.beginTime = beginTime
            layer.beginTime = SpoilerDustPlan.resumedBeginTime(
                localTimeAfterReset: layer.convertTime(CACurrentMediaTime(), from: nil),
                pausedOffset: pausedOffset
            )
        }
    }

    package static func fade(_ layer: CALayer, from: Float, to: Float, duration: Double, curve: CAMediaTimingFunctionName) {
        let a = CABasicAnimation("opacity", from: from, to: to, seconds: duration, curve: .init(name: curve))
        a.isRemovedOnCompletion = false
        a.fillMode = .forwards
        layer.opacity = to
        layer.add(a, forKey: "opacity")
    }
}
