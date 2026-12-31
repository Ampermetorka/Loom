import Foundation
import LoomGeometry

public enum LoomFocusTraversal {
    public static let revealMargin: CGFloat = 8

    private static func selectedChild(of element: Element) -> Element? {
        if element.kind == .fits { return element.chosenAlternative }
        let pages = element.layoutChildren
        return pages.isEmpty ? nil : pages[element.selectedPage]
    }

    private static func includes(_ child: Element, in parent: Element) -> Bool {
        !(parent.kind == .fits || parent.isPager) || selectedChild(of: parent) === child
    }

    public static func isVisible(_ element: Element, in runtime: LoomRustSession, forTab: Bool) -> Bool {
        for child in sequence(first: element, next: \.parent) {
            if child.style.hidden || forTab && child.style.skipsTab { return false }
            if child === runtime.root { return true }
            if !child.kind.isTransparent, let container = child.layoutParent, !includes(child, in: container) { return false }
        }
        return false
    }

    public static func isWithheld(_ e: Element, readsSensitive: Bool) -> Bool {
        sequence(first: e, next: \.parent).contains { $0.style.hidden || LoomAccessibilityRole.isWithheld($0.style.accessibilityRole, readsSensitive: readsSensitive) }
    }

    public static func fieldId(_ e: Element) -> String? {
        sequence(first: e, next: \.parent).first { !$0.style.id.isEmpty }?.style.id
    }

    public static func firstScroll(in root: Element, isVisible: (Element) -> Bool = { !$0.style.hidden },
                                   matches: (Element) -> Bool = { $0.kind == .scroll && $0.maxScrollOffset > 0 }) -> Element? {
        guard isVisible(root) else { return nil }
        if matches(root) { return root }
        if root.kind == .fits || root.isPager { return selectedChild(of: root).flatMap { firstScroll(in: $0, isVisible: isVisible, matches: matches) } }
        for child in root.children {
            if let found = firstScroll(in: child, isVisible: isVisible, matches: matches) { return found }
        }
        return nil
    }

    public static func absoluteFrame(_ e: Element) -> CGRect { e.layoutFrameInRoot }

    private static func focusFrame(_ e: Element) -> CGRect { e.frameInRoot(from: e.frame) }

    package static func reveal(_ e: Element, scroll: (Element, CGFloat) -> Void) {
        for scrollView in sequence(first: e, next: \.layoutParent).dropFirst() where scrollView.kind.isScroll {
            let frame = focusFrame(e), viewport = focusFrame(scrollView), horizontal = scrollView.kind == .hscroll
            let start = horizontal ? frame.minX - viewport.minX : frame.minY - (viewport.minY + scrollView.contentInsetTop)
            let end = horizontal ? frame.maxX - viewport.maxX : frame.maxY - (viewport.maxY - scrollView.contentInsetBottom)
            if start < 0 { scroll(scrollView, start - revealMargin) }
            else if end > 0 { scroll(scrollView, end + revealMargin) }
        }
    }

    public static func ring(around e: Element, in runtime: LoomRustSession, drawn: ((Element) -> CGRect)? = nil) -> (frame: CGRect, radius: CGFloat)? {
        let place = drawn ?? focusFrame
        let frame = place(e)
        var ring = frame.insetBy(dx: -3, dy: -3)
        let radius = max(4, min(e.style.cornerRadius + 3, ring.height / 2))
        var top = e
        while !top.style.hidden, let ancestor = top.parent {
            if ancestor.kind.isScroll {
                let viewport = place(ancestor)
                guard viewport.intersects(frame) else { return nil }
                ring = ring.intersection(viewport.insetBy(dx: -3, dy: -3))
            }
            top = ancestor
        }
        return top === runtime.root && !top.style.hidden ? (ring, radius) : nil
    }
}
