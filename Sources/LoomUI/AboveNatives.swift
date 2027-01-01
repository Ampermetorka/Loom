import Foundation
import LoomCore

extension LoomView: LoomRaisedOwner {
    package func takesRaisedPress(at point: CGPoint, in content: CALayer) -> Bool { rustPage?.hitsForeground(point) ?? false }
}

extension LoomView {
    public func mountedMediaDocument(for _: Element) -> LoomPlatformView? { nil }

    func raisedLayerHost(forLift: Bool = false) -> LoomRaisedView {
        if !forLift, let raisedView { return raisedView }
        let v = LoomRaisedView(frame: bounds)
        if forLift {
            if focusedInputElement != nil, window?.makeFirstResponder(self) == true { focus(nil) }
            return v
        }
        v.owner = self
        if rustPage?.isLive == true { v.content.opacity = 0 }
        v.fit(bounds)
        raisedView = v
        addSubview(v, positioned: .above, relativeTo: nil)
        return v
    }

    func syncRaisedView(animation: Double) {
        guard let raisedView, !prunePlane(delay: animation) else { return }
        raisedView.fit(bounds)
        raiseAboveNatives()
    }

    @discardableResult
    private func prunePlane(delay: Double, tries: Int = LoomRaisedPrune.tries) -> Bool {
        guard let view = raisedView else { return false }
        switch LoomRaisedPrune(used: rustPage?.hasUpperPlane == true, empty: view.subviews.isEmpty && view.content.sublayers?.isEmpty != false, delay: delay, tries: tries) {
        case .keep: return false
        case .remove:
            view.removeFromSuperview()
            raisedView = nil
            return true
        case let .retry(wait, tries):
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in self?.prunePlane(delay: LoomRaisedPrune.retryDelay, tries: tries) }
            return false
        }
    }

    func raiseAboveNatives() {
        guard let v = raisedView, v.superview === self else { return }
        let lift = rustPage?.liftHost ?? dropShield.flatMap { $0.superview === self ? $0 : nil }
        restack(v, below: lift)
    }

    func raisedParent(for e: Element) -> LoomRaisedView? {
        if let page = rustPage, let host = page.liftHost, page.lifted.contains(ObjectIdentifier(e)) || page.inputLayer(e)?.isDescendant(of: host.content) == true { return host }
        return rustPage?.raisesInput(e) == true ? raisedView : nil
    }
}
