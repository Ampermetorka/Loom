import AppKit
import LoomCore

package protocol LoomRaisedOwner: LoomHost {
    func takesRaisedPress(at point: CGPoint, in content: CALayer) -> Bool
}

package final class LoomRaisedView: NSView {
    package let plane: LoomRaisedPlane
    package weak var owner: LoomRaisedOwner?
    package let content = CALayer()

    package init(frame frameRect: NSRect, plane: LoomRaisedPlane = .above) {
        self.plane = plane
        super.init(frame: frameRect)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        layer?.masksToBounds = true
        if plane.fillsHost {
            autoresizingMask = [.width, .height]
            layer?.zPosition = LoomRaisedPlane.belowZ
        }
        content.anchorPoint = .zero
        content.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull()]
        layer?.addSublayer(content)
    }

    required init?(coder: NSCoder) { fatalError() }

    package override var isFlipped: Bool { true }
    package override var wantsUpdateLayer: Bool { true }
    package override func updateLayer() {}
    package override func isAccessibilityElement() -> Bool { false }
    package override func accessibilityChildren() -> [Any]? { plane.answers ? super.accessibilityChildren() : nil }
    package override func menu(for event: NSEvent) -> NSMenu? { plane.answers ? super.menu(for: event) : nil }

    package override func hitTest(_ point: NSPoint) -> NSView? {
        guard plane.takesPress(isHidden: isHidden, isOwned: owner != nil), let owner else { return nil }
        if let v = super.hitTest(point), v !== self { return v }
        return owner.takesRaisedPress(at: convert(point, from: superview), in: content) ? owner.appKitView : nil
    }

    package func fit(_ bounds: CGRect) {
        if frame != bounds { frame = bounds }
        let inner = CGRect(origin: .zero, size: bounds.size)
        if content.frame != inner {
            LoomLayerTransaction.begin(animated: false)
            content.frame = inner
            LoomLayerTransaction.commit()
        }
    }
}

package extension NSView {
    func restack(_ view: NSView, below ceiling: NSView?) {
        let views = subviews
        guard let index = views.firstIndex(of: view) else { return }
        let limit = ceiling.flatMap { views.firstIndex(of: $0) }
        guard ceiling == nil || limit != nil, let move = LoomScrollPlane.move(from: index, below: limit, count: views.count) else { return }
        switch move {
        case let .below(neighbour): addSubview(view, positioned: .below, relativeTo: views[neighbour])
        case .top: addSubview(view, positioned: .above, relativeTo: nil)
        }
    }
}
