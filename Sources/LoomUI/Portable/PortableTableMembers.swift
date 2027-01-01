#if LOOM_PORTABLE
import Foundation
import LoomCore

public extension LoomView {
    var isApplyingScroll: Bool { scrolling.isNotifying }
    var scrollAppliedWithinListWindow: Bool { false }
    func isAccessibilityElement() -> Bool { hostAccessibilityIsElement?() ?? !isAccessibilityHidden }
    func mountedMediaDocument(for scroll: Element) -> LoomHostView? {
        let host = scrollContentHost ?? LoomHostView(frame: .zero), place = rect(of: scroll)
        let frame = CGRect(x: place.minX - scroll.scrollOffset.x, y: place.minY - scroll.scrollOffset.y, width: place.width, height: place.height + scroll.maxScrollOffset)
        if host.frame != frame {
            host.collectingPlacement = host.subviews.isEmpty && host.frame.size == frame.size
            host.frame = frame
        }
        if host.superview !== self { host.isEventLess = true; addSubview(host); scrollContentHost = host }
        return host
    }

    var pointerCursor: ((CGPoint) -> String?)? {
        get { surface.pointerCursor }
        set { surface.pointerCursor = newValue }
    }
    func setPointerCursor(_ name: ((CGPoint) -> String?)?) { pointerCursor = name }
    func isLifted(_ element: Element) -> Bool { surface.isLifted(element) || unprojectedFrame(of: element) != nil }

    func textAction(at point: CGPoint) -> (id: String, payload: Value, frame: CGRect, cursor: String)? {
        surface.textAction(at: point).map { hit in (hit.id, hit.payload, hit.frame, hit.cursor) }
    }
}

extension LoomView {
    func prepareRenderedImage() { updateIfPending() }
    func didAutoscroll(_ element: Element) {}
}
#endif
