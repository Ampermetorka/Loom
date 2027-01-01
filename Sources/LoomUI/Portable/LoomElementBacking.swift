import LoomApp; import LoomCore
import LoomGeometry

public final class LoomElementBacking {
    #if LOOM_PORTABLE
    private weak var view: LoomView?
    #else
    private weak var view: (any LoomPageView)?
    #endif
    private weak var element: Element?
    private let target: LoomBackingTarget
    private var isHidden = false
    #if LOOM_PORTABLE
    private var hideGeneration = 0
    #endif

    public init(_ element: Element, in page: any LoomPageView, withHosted: Bool = false) {
        #if LOOM_PORTABLE
        let view = page as! LoomView
        #else
        let view = page
        #endif
        self.view = view
        self.element = element
        target = LoomBackingTarget(element, in: view, withHosted: withHosted)
    }

    deinit { show() }

    public var isAttached: Bool {
        guard let view, let element else { return false }
        return target.isAttached(element, in: view)
    }

    public func picture(scale: CGFloat? = nil) -> LoomPixelImage? {
        guard let view, let element else { return nil }
        let frame = target.frame(of: element, in: view)
        let scale = scale ?? max(1, view.window?.backingScaleFactor ?? target.contentsScale)
        guard LoomElementPicturePlan.fits(frame.size, scale: scale) else { return nil }
        return target.picture(of: element, in: view, frame: frame, scale: scale)
    }

    public func displayed(in frame: CGRect) -> (frame: CGRect, image: LoomPixelImage)? {
        guard let view else { return nil }
        return target.displayed(in: frame, element: element, view: view)
    }

    public func hide(for seconds: TimeInterval? = nil) {
        #if LOOM_PORTABLE
        if let seconds {
            let generation = hideGeneration
            DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
                guard let self, self.hideGeneration == generation else { return }
                self.show()
            }
        }
        #endif
        guard !isHidden else { return }
        isHidden = true
        target.conceal(true, element: element, in: view, for: seconds)
    }

    public func show() {
        guard isHidden else { return }
        isHidden = false
        #if LOOM_PORTABLE
        hideGeneration &+= 1
        #endif
        target.conceal(false, element: element, in: view, for: nil)
    }
}

extension LoomElementPicturePlan {
    static func displayedArea(_ frame: CGRect, model: CGRect, shown: CGRect, visible: CGRect) -> CGRect {
        frame.offsetBy(dx: shown.minX - model.minX, dy: shown.minY - model.minY).intersection(visible)
    }
}
