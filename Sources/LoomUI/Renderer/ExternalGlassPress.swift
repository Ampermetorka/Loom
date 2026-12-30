import CLoomHost
import Foundation
import LoomCore
import LoomGeometry
#if LOOM_PORTABLE
@_spi(LoomDesktop) import LoomUI
#endif

final class ExternalGlassPress {
    public weak var element: Element?
    let id: String
    let forwarded: Bool
    let target: LoomTransform3D
    let start: Double
    let lift: Bool?

    init(_ element: Element, to target: LoomTransform3D, timing: LoomCurve?, forwarded: Bool) {
        self.forwarded = forwarded
        (self.element, id, self.target, start) = (element, element.style.id, target, GlassClock.now())
        lift = timing.map { $0 == LoomGlassPressMotion.liftOn.timing }
    }

    static func supports(_ transform: LoomTransform3D) -> Bool {
        var planar = LoomTransform3D.identity
        (planar.m11, planar.m22, planar.m41, planar.m42) = (transform.m11, transform.m22, transform.m41, transform.m42)
        return transform == planar && planar.m11 > 0 && planar.m22 > 0
            && [planar.m11, planar.m22, planar.m41, planar.m42].allSatisfy { Float($0).isFinite }
    }
}

extension Painter {
    func setExternalGlassPress(_ element: Element, to target: LoomTransform3D, timing: LoomCurve?, forwarded: Bool = false) {
        let key = ObjectIdentifier(element)
        let held = externalGlassPresses[key].flatMap { $0.element === element && $0.id == element.style.id ? $0 : nil }
        let target = reducesMotion ? .identity : target
        let timing = reducesMotion ? nil : timing
        if let held, held.forwarded == forwarded, held.target == target, timing != nil { return }
        if held == nil, target.isIdentity { return }
        externalGlassPresses[key] = target.isIdentity && (timing == nil || !forwarded) ? nil : ExternalGlassPress(element, to: target, timing: timing, forwarded: forwarded)
        glassPressesChanged = true
        requestHostFrame(163)
    }

    func externalGlassPose(_ element: Element, size: CGSize) -> Affine? {
        guard let press = externalGlassPresses[ObjectIdentifier(element)], press.element === element else { return nil }
        let pose = press.target
        guard !pose.isIdentity else { return nil }
        let anchor = element.style.transformAnchor
        let x = Double(size.width * anchor.x), y = Double(size.height * anchor.y)
        let scaleX = Double(pose.m11), scaleY = Double(pose.m22)
        return Affine(a: scaleX, d: scaleY, tx: x * (1 - scaleX) + Double(pose.m41), ty: y * (1 - scaleY) + Double(pose.m42))
    }

    func cancelExternalGlassPresses() {
        guard !externalGlassPresses.isEmpty else { return }
        externalGlassPresses = externalGlassPresses.filter { _, press in press.target.isIdentity }
        glassPressesChanged = true
        requestHostFrame(164)
    }
}

#if LOOM_PORTABLE
@_spi(LoomDesktop) extension Screen: LoomDesktopGlassPressSurface {
    public func canPressGlass(_ element: Element) -> Bool {
        painter.canPressGlass(element, in: runtime.root)
    }

    public func pressGlass(_ element: Element, transform: LoomTransform3D?, timing: LoomCurve?) -> Bool {
        let target = transform ?? .identity
        guard ExternalGlassPress.supports(target) else { return false }
        painter.setExternalGlassPress(element, to: target, timing: timing, forwarded: true)
        return true
    }

    public func pressedGlassFrame(of element: Element) -> CGRect? {
        let bounds = CGRect(origin: .zero, size: element.layerFrame.size)
        guard canPressGlass(element) else { return nil }
        let press: Affine
        if let page = hostedPage {
            guard let shown = page.glassPose(of: element, time: GlassClock.now()) else { return nil }
            press = shown
        } else if let local = painter.externalGlassPose(element, size: bounds.size) {
            press = local
        } else { return nil }
        return press.then(layer(element)).bounds(bounds)
    }

    public func cancelExternalGlassPresses() {
        painter.cancelExternalGlassPresses()
        for child in nested.values { child.cancelExternalGlassPresses() }
    }
}
#endif
