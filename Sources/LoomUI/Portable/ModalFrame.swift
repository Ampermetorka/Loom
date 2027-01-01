import Foundation
import LoomApp; import LoomCore
import LoomNavigation

final class ModalFrame {
    let page: LoomView
    private(set) weak var root: LoomPlatformView?
    let box = LoomPresentationHost(frame: .zero)
    var isMorphing = false
    var onUpdate: (() -> Void)?

    init(_ page: LoomView, in root: LoomPlatformView) {
        (self.page, self.root) = (page, root)
        for view in [root, page] { view.autoresizingMask = [.width, .height] }
        page.nativesFollowPaintOrder = true
        page.usesWindowPointerForPressTarget = { $0.kind == .button }
        page.backgroundToken = "clear"
        page.acceptsFocus = false
        (box.followsElementFrame, box.blocksMisses) = (true, true)
    }

    func open() {
        page.onUpdate = { [weak self, next = page.onUpdate] metrics in
            next?(metrics)
            self?.syncBox()
            self?.onUpdate?()
        }
        Self.joinRunLoopCommit()
        syncBox()
        if page.presentationRoutes.isEmpty || page.hasPendingUpdate { page.updateNow() }
        box.frame = boxFrame
    }

    func hides(_ area: CGRect) -> Bool {
        guard let root, !root.isHidden, root.frame.contains(area) else { return false }
        return LoomWindowCover.hides(page.bounds, by: page.runtime.root, frame: { page.rect(of: $0) }, alpha: { page.theme.color($0, default: "clear").alpha })
    }

    func resize(to size: CGSize) {
        page.runtime.set("bw", .double(Double(size.width)))
        page.runtime.set("bh", .double(Double(size.height)))
    }

    func reattach(_ view: LoomHost) {
        guard view === box else { return }
        attachBox()
        box.frame = boxFrame
    }

    func set(_ values: [String: Value], animation: (duration: Double, curve: LoomCurve?)? = nil) {
        var changed = false
        for (key, value) in values where self.value(key) != value {
            page.runtime.set(key, value)
            changed = true
        }
        guard changed else { return }
        Self.joinRunLoopCommit()
        if let animation { page.runtime.animateNextFlush(animation.duration, curve: animation.curve) }
        page.updateNow()
    }

    func value(_ key: String) -> Value? { page.runtime.value(of: key) }

    func field(_ key: String, _ name: String) -> Value? { value(key).flatMap { LoomSurfaceValues.field($0, name) } }

    var windowMotion: [(carrier: String, target: LoomKeyframeTarget)] { root.map { [("chrome", $0), ("box", box)] } ?? [] }

    func play(_ event: String, _ arguments: [Value], onto elements: [String: [String]] = [:],
              moving targets: [(carrier: String, target: LoomKeyframeTarget)] = [], holdsLastFrame: Bool = false, completion: (() -> Void)? = nil) {
        Self.joinRunLoopCommit()
        _ = page.handle(event, arguments)
        var pending = completion
        let last = completion == nil ? nil : field("moves", "done")?.asString
        for (carrier, target) in targets {
            let ends = carrier == last
            if page.mirrorKeyframes(of: "modal.motion.\(carrier)", onto: target, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: ends ? pending : nil), ends { pending = nil }
        }
        for (carrier, ids) in elements {
            for layer in ids.flatMap({ id in page.element(id: id)?.appKitLayer.map { [$0] } ?? page.attachmentLayers(id: id) }) {
                _ = page.mirrorKeyframes(of: "modal.motion.\(carrier)", onto: layer)
            }
        }
        pending?()
        page.forgetKeyframeMirrors()
    }

    private func layout(_ id: String) -> CGRect? { page.pageRect(id, skipHidden: false, layoutOnly: true) }

    private func layoutInBox(_ id: String) -> CGRect? {
        guard let frame = layout(id) else { return nil }
        let origin = boxFrame.origin
        return frame.offsetBy(dx: -origin.x, dy: -origin.y)
    }

    var boxFrame: CGRect { layout("modal.container") ?? .zero }
    var pageFrame: CGRect { layoutInBox("modal.page") ?? clipFrame }
    var clipFrame: CGRect { layoutInBox("modal.content") ?? box.bounds }

    private func syncBox() {
        guard !isMorphing else { return }
        if let container = page.element(id: "modal.container") {
            guard box.element !== container || page.presentationRoutes.isEmpty else { return }
            if box.superview == nil { page.addSubview(box) }
            page.setPresentationHosts([(container, box)])
        } else if !page.presentationRoutes.isEmpty {
            page.setPresentationHosts([])
            box.removeFromSuperview()
        }
    }
}
