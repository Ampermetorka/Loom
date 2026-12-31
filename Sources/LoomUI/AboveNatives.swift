import Foundation
import LoomCore

final class LoomRaisedAnchor {
    var origin = CGPoint.zero, clip = CGRect.zero
    let layer = CALayer()
}

extension LoomView: LoomRaisedOwner {
    package func takesRaisedPress(at point: CGPoint, in content: CALayer) -> Bool { rustPage?.hitsForeground(point) ?? false }
}

extension LoomView {
    static let belowPlaneZ = LoomRaisedPlane.belowZ

    public func mountedMediaDocument(for scroll: Element) -> LoomMediaDocumentView? {
        guard let container = mediaContainers[ObjectIdentifier(scroll)], container.superview === self else { return nil }
        return container.document
    }

    func raisedLayerHost(forLift: Bool = false, below: Bool = false) -> LoomRaisedView {
        if !forLift, let view = below ? belowView : raisedView { return view }
        let v = LoomRaisedView(frame: bounds, plane: below ? .below : .above)
        if forLift {
            if focusedInputElement != nil, window?.makeFirstResponder(self) == true { focus(nil) }
            return v
        }
        v.owner = self
        if rustPage?.isLive == true { v.content.opacity = 0 }
        v.fit(bounds)
        if below { belowView = v } else { raisedView = v }
        addSubview(v, positioned: below ? .below : .above, relativeTo: nil)
        return v
    }

    func syncRaisedView(animation: Double, below: Bool = false) {
        guard let view = below ? belowView : raisedView, !prunePlane(below: below, delay: animation) else { return }
        view.fit(bounds)
        if !below { raiseAboveNatives() }
    }

    @discardableResult
    private func prunePlane(below: Bool, delay: Double, tries: Int = LoomRaisedPrune.tries) -> Bool {
        guard let view = below ? belowView : raisedView else { return false }
        let used = below ? !renderer.lowered.isEmpty : !renderer.raised.isEmpty || rustPage?.hasUpperPlane == true
        switch LoomRaisedPrune(used: used, empty: view.subviews.isEmpty && view.content.sublayers?.isEmpty != false, delay: delay, tries: tries) {
        case .keep: return false
        case .remove:
            view.removeFromSuperview()
            if below { belowView = nil } else { raisedView = nil }
            return true
        case let .retry(wait, tries):
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in self?.prunePlane(below: below, delay: LoomRaisedPrune.retryDelay, tries: tries) }
            return false
        }
    }

    func raiseAboveNatives() {
        guard let v = raisedView, v.superview === self else { return }
        let lift = rustPage?.liftHost ?? dropShield.flatMap { $0.superview === self ? $0 : nil }
        let overlay = rustDeferredLayout ? mediaScrollOverlay?.superview?.superview as? LoomMediaScrollContainer : nil
        if let overlay { restack(overlay, below: lift) }
        restack(v, below: overlay ?? lift)
    }

    func raisedParent(for e: Element) -> LoomRaisedView? {
        if let page = rustPage, let host = page.liftHost, page.lifted.contains(ObjectIdentifier(e)) || page.inputLayer(e)?.isDescendant(of: host.content) == true { return host }
        return rustPage?.raisesInput(e) == true ? raisedView : nil
    }
}
