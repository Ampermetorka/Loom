import AppKit

final class RetinaTestWindow: NSWindow {
    override var backingScaleFactor: CGFloat { 2 }

    convenience init(_ view: NSView, style: NSWindow.StyleMask = .borderless, deferred: Bool = false) {
        self.init(contentRect: view.frame, styleMask: style, backing: .buffered, defer: deferred)
        (isReleasedWhenClosed, contentView) = (false, view)
    }
}
