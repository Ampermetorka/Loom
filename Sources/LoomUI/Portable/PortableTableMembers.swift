#if LOOM_PORTABLE
import Foundation
import LoomCore

public extension LoomView {
    var isApplyingScroll: Bool { scrolling.isNotifying }
    var scrollAppliedWithinListWindow: Bool { false }
    func isAccessibilityElement() -> Bool { hostAccessibilityIsElement?() ?? !isAccessibilityHidden }

    func setPointerCursor(_ name: ((CGPoint) -> String?)?) { surface.pointerCursor = name }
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
