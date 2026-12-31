import Foundation
import LoomApp; import LoomCore
import LoomNavigation

final class LoomModalStage {
    let window: LoomPlatformWindow
    let parentView: LoomPlatformView?
    var presents: ((LoomPlatformWindow) -> Bool)?
    private(set) weak var held: LoomPlatformView?
    private let source: (() -> LoomPlatformView?)?
    private let region: (() -> LoomDocumentModal.Region?)?

    init(window: LoomPlatformWindow, parentView: LoomPlatformView?, source: (() -> LoomPlatformView?)?, region: (() -> LoomDocumentModal.Region?)?) {
        (self.window, self.parentView) = (window, parentView)
        (self.source, self.region) = (source, region)
    }

    var hasSource: Bool { source != nil }
    var hasRegion: Bool { region != nil }
    var root: LoomHost? { parentView ?? window.contentView }
    var bounds: CGRect? { root?.bounds }

    func morphCandidate() -> LoomPlatformView? {
        source?().flatMap { offersMorph($0, $0.bounds, isHeld: $0 === held) ? $0 : nil }
    }

    func morphRegionCandidate() -> LoomDocumentModal.Region? {
        region?().flatMap { offersMorph($0.view, $0.rect) ? $0 : nil }
    }

    private func offersMorph(_ view: LoomPlatformView, _ rect: CGRect, isHeld: Bool = false) -> Bool {
        ModalMorphSource.accepts(inWindow: view.window === window, held: isHeld, hidden: view.isHiddenOrHasHiddenAncestor, bounds: rect)
    }

    func hold(_ view: LoomPlatformView) -> () -> Void {
        held = view
        return LoomDocumentModal.host.hold(view)
    }

    func letGo() { held = nil }

    func insertionAnchor(in root: LoomHost, isOverlay: Bool) -> LoomHost? {
        guard !isOverlay, let subviews = root.appKitView?.subviews else { return nil }
        return subviews.first(where: LoomDocumentModal.isOverlayRoot) ?? subviews.first(where: LoomDocumentModal.host.floatsAbove)
    }

    func focus(_ target: LoomFocusTarget?) { window.makeFirstResponder(target as? LoomPlatformResponder) }

    func rect(fromScreen rect: CGRect, in view: LoomPlatformView) -> CGRect {
        view.convert(window.rect(fromScreen: rect), from: nil)
    }
}

extension LoomHost {
    func addHost(_ child: LoomHost, below sibling: LoomHost? = nil) {
        guard let parent = appKitView, let child = child.appKitView else { return }
        if let sibling = sibling?.appKitView {
            parent.addSubview(child, positioned: .below, relativeTo: sibling)
        } else {
            parent.addSubview(child)
        }
    }
}

extension LoomDocumentModal {
    static func hideSource<Source: ModalHeldSource>(_ view: Source) -> () -> Void {
        let hold = ModalSourceHold<Source>()
        hold.hold(view)
        return hold.release
    }
}

struct ModalLiveControl {
    let layer: LoomPlatformLayer
    let host: LoomPlatformView
}

extension ModalMorphOrigin.Control where Image == LoomPixelImage, Corners == LoomPlatformCorners, Live == ModalLiveControl {
    init(view: LoomPlatformView, in target: LoomPlatformView, shape: @escaping (LoomPlatformView) -> (radius: CGFloat, corners: LoomPlatformCorners)) {
        self.init(live: nil, shape: {
            let rect = target.convert(view.bounds, from: view)
            let outline = shape(view)
            return .init(rect: rect, radius: outline.radius, corners: outline.corners)
        })
    }

    init(region: LoomDocumentModal.Region, isHeld: Bool, in target: LoomPlatformView) {
        self.init(live: region.landingLayer.map { landing in
            { isHeld ? landing().map { ModalLiveControl(layer: $0, host: region.view) } : nil }
        }, shape: {
            .init(rect: target.convert(region.rect, from: region.view), radius: region.cornerRadius, corners: LoomModalMorph.allCorners)
        })
    }
}
