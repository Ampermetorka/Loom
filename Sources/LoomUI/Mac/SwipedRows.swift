import AppKit
import LoomCore

public struct LoomRevealIcon {
    let layer: CALayer
    let size: CGSize
    let verticalOffset: CGFloat
    let setPlaying: (Bool) -> Void

    public init(layer: CALayer, size: CGSize, verticalOffset: CGFloat, setPlaying: @escaping (Bool) -> Void) {
        self.layer = layer
        self.size = size
        self.verticalOffset = verticalOffset
        self.setPlaying = setPlaying
    }
}

public typealias LoomRevealIconFactory = (_ action: String, _ color: CGColor, _ maxSide: CGFloat, _ displayScale: CGFloat) -> LoomRevealIcon?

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

    var isRevealScrollInverted: Bool { revealScrollInverted?() ?? LoomView.isScrollInverted }

    func revealScrollStarted() { pendingReveal = nil; layerScroll?.yieldTouch() }

    func replayRevealScroll(_ held: LoomSwipeHeldEvent) { if let event = held.event.appKitEvent { scrollWheelAfterReveal(event, at: held.point) } }

    func claimRevealScroll(_ event: LoomInputEvent) { if let event = event.appKitEvent { onClaimedRevealScroll?(event) } }
}
