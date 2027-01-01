#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomNavigation

public typealias LoomPlatformLayer = SimpleLayer

extension SimpleLayer: Equatable {
    public static func == (a: SimpleLayer, b: SimpleLayer) -> Bool { a === b }
}

public typealias LoomPlatformCorners = CACornerMask

public enum LoomModalMorph {
    public static let allCorners = LoomPlatformCorners.all
    public static var reduceMotion: () -> Bool = { LoomPortableInput.shared.reducesMotion }
    public static var beep: () -> Void = {}
    public static var arrowCursor: () -> Void = {}

    static func prepare(_ views: [LoomHostView], attach: () -> Void) -> () -> Void {
        attach()
        return {}
    }
}

extension LoomDocumentModal {
    static func engineMorph(_ request: MorphRequest) -> LoomDocumentModalMorphing? {
        if let bubble = LoomModalBubble(request) { return bubble }
        request.completion()
        return nil
    }

    static func hideSource(_ view: LoomHostView) -> () -> Void {
        let opacity = view.alphaValue
        view.alphaValue = 0
        return { [weak view] in view?.alphaValue = opacity }
    }
}

extension LoomHostWindow {
    var isComposing: Bool {
        if let view = focusTarget as? LoomView, view.isComposingText { return true }
        if let input = focusTarget as? LoomViewInput, input.view?.isComposingText == true { return true }
        return (self as? LoomViewWindow)?.system?.isComposingText == true
    }
}

extension ModalFrame {
    var outline: CGFloat { get { page.cornerRadius } set { page.cornerRadius = newValue } }
    func attachBox() { page.takeSubview(box) }
    static func joinRunLoopCommit() {}
}
#endif
