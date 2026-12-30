import CLoomBridge
import Foundation
import LoomCore

enum LoomAccessibilityReveal {
    static func scroll(to e: Element, everywhere: Bool, isAttached: () -> Bool, _ move: (Element, CGFloat) -> Void) {
        var parent = e.layoutParent
        while let ancestor = parent {
            if everywhere, !isAttached() { return }
            if ancestor.kind.isScroll {
                let frame = LoomFocusTraversal.absoluteFrame(e), viewport = LoomFocusTraversal.absoluteFrame(ancestor)
                let isStrip = ancestor.kind == .hscroll
                let distance = isStrip
                    ? loom_access_distance(frame.minX, frame.maxX, viewport.minX, viewport.maxX)
                    : loom_access_distance(frame.minY, frame.maxY, viewport.minY + ancestor.contentInsetTop, viewport.maxY - ancestor.contentInsetBottom)
                if !distance.isNaN { move(ancestor, distance) }
                if !isStrip, !everywhere { return }
            }
            parent = ancestor.layoutParent
        }
    }
}
