import AppKit
import LoomCore

extension LoomView {
    func stretchStrip(_ strip: Element, with event: NSEvent) -> Bool {
        guard scrollElasticity != .none, event.hasPreciseScrollingDeltas, !event.phase.isEmpty || !event.momentumPhase.isEmpty,
              let move = rustPage?.stripMove([.string("stripStretch"), .bool(stretchedStrip === strip), .double(strip.scrollOffset.x), .double(stripScale(strip)), .double(LoomHostClock.now),
                                              .double(event.scrollingDeltaX), .double(event.timestamp), .int(Int(bitPattern: event.phase.rawValue))]) else { return false }
        if stretchedStrip !== strip { endStripStretch() }
        stretchedStrip = strip
        placeStrip(strip, at: move.offset)
        paceStrip(settling: move.settling)
        return true
    }

    func releaseStretchedStrip() {
        guard let strip = stretchedStrip, strip.rendered, var reply = rustPage?.observe([.string("stripRelease"), .double(strip.scrollOffset.x), .double(stripScale(strip)), .double(LoomHostClock.now)]) else { return }
        paceStrip(settling: reply.byte() == 1)
    }

    private func stripScale(_ strip: Element) -> CGFloat { max(1, (strip.renderObject as? LoomMotionLayer)?.contentsScale ?? 2) }

    private func paceStrip(settling: Bool) {
        if !settling {
            stopStripFrames?()
            stopStripFrames = nil
        } else if stopStripFrames == nil {
            stopStripFrames = loomScrollFrames { [weak self] _ in self?.settleStrip() }
        }
    }

    private func settleStrip() {
        guard let strip = stretchedStrip, strip.rendered, let move = rustPage?.stripMove([.string("stripSettle"), .double(strip.scrollOffset.x), .double(LoomHostClock.now)]) else { return endStripStretch() }
        placeStrip(strip, at: move.offset)
        if !move.settling { endStripStretch() }
    }

    private func placeStrip(_ strip: Element, at x: CGFloat) {
        guard x != strip.scrollOffset.x else { return }
        strip.elasticOffsets = true
        strip.scrollOffset.x = x
        applyScroll(strip)
        refreshHover(scrolled: strip)
    }

    func endStripStretch() {
        stopStripFrames?()
        stopStripFrames = nil
        stretchedStrip?.elasticOffsets = false
        stretchedStrip = nil
    }
}
