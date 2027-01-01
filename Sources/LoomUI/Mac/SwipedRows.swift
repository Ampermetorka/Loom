import AppKit
import LoomCore

struct LoomSwipeHeldEvent {
    let event: LoomInputEvent
    let point: CGPoint
}

/// The swiped row is the Rust page's: the view hands it the wheel and reads back what it holds open.
extension LoomView {
    public var isRevealActive: Bool { pageRow?.isActive == true }

    public var isRevealOpen: Bool { pageRow?.isOpen == true }

    public var isTrackingReveal: Bool { pageRow?.isTracked == true }

    var openRowHasEdge: Bool { pageRow?.hasEdge == true }

    public func closeReveal(animated: Bool = true) {
        rustPage?.closeRows(animated: animated)
    }

    func finishAllReveals() {
        heldRowWheel = nil
        rustPage?.closeRows(animated: false, drops: true)
    }

    public func handleRevealScrollWheel(_ event: LoomInputEvent, at point: CGPoint?) -> Bool {
        rustPage?.wheelRows(event, at: point) ?? false
    }

    var isRevealScrollInverted: Bool { revealScrollInverted?() ?? LoomPlatformView.isScrollInverted }

    func revealScrollStarted() { pendingReveal = nil; layerScroll?.yieldTouch() }

    func replayRevealScroll(_ held: LoomSwipeHeldEvent) { if let event = held.event.appKitEvent { scrollWheelAfterReveal(event, at: held.point) } }

    func claimRevealScroll(_ event: LoomInputEvent) { if let event = event.appKitEvent { onClaimedRevealScroll?(event) } }
}
