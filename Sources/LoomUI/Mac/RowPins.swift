import Foundation
import LoomCore
import LoomCoreAnimationCA

final class LoomRowPins: LoomViewPlugin {
    private weak var view: LoomView?
    let changes = LoomPinLayers()
    let follower = LoomGlideFollower(key: "loom.rowPin.glide")
    private var heldOrigin: CGFloat?
    private var motionSerial = 0, placing = false, pending = false
    var releaseTrack: (layer: CALayer, key: String)?
    private var reducesMotion: Bool { LoomStandardLibrary.reduceMotionOverride ?? LoomMotionPreferences.reduceMotion }
    private(set) var glide: LoomGlidePath?
    private(set) var rowSlide: (animation: CABasicAnimation, distance: CGFloat)? {
        didSet { releaseTrack = nil }
    }
    private(set) var transition: (duration: Double, timing: CAMediaTimingFunction)?

    init(view: LoomView) { self.view = view }

    var needs: LoomPluginNeeds { [.transforms, .hitMapping] }
    var blocksScrollFastPath: Bool { false }

    func didRender(_: LoomView) {}

    func detach(_ view: LoomView) { rowSlide = nil; follower.stopAll() }

    func shift(for element: Element) -> CGFloat? {
        guard let view, view.rowPinSource != nil, element.style.rowPin != .null else { return nil }
        return changes.layers.keys.first { view.runtime.projectedElement(instance: $0) === element }.flatMap(changes.shift)
    }

    func nextMotionKey() -> String { motionSerial &+= 1; return "loom.rowPin.move.\(motionSerial)" }

    func sourceChanged() {
        follower.stopAll()
        heldOrigin = nil
        rowSlide = nil
        transition = nil
        changes.holding = false
        changes.release = nil
        place()
    }

    func prepare() -> LoomPinLayers? {
        let source = view?.rowPinSource
        guard source != nil || changes.source != 0 else { return nil }
        let id = source?.runtime.pageSession?.handle?.id ?? 0
        let selected = changes.source == id ? changes.sourceScroll : nil
        changes.source = id
        if let source, let place = source.rustPage?.pinScroll(selected), let scroll = place.element {
            glide = Self.flightPath(of: scroll, page: source.rustPage)
            changes.presentation = .list([.int(place.instance), .double(Double(scroll.scrollPosition)), .bool(view?.window == nil || reducesMotion || source.isGliding(scroll)),
                                         .bool(rowSlide != nil), .list((glide?.times ?? []).map(Value.double)),
                                         .list((glide?.offsets ?? []).map { .double(Double($0)) })])
        } else {
            glide = nil
            changes.presentation = .list([])
        }
        return changes
    }

    func hold() {
        guard !changes.holding else { return }
        transition = nil
        rowSlide = nil
        heldOrigin = view?.rowPinSource?.rustPage?.pinScroll(changes.sourceScroll)?.element?.rowMotionOrigin
        place()
        changes.holding = true
    }

    func followRows(_ animation: CABasicAnimation, at origin: CGFloat) {
        if let heldOrigin { rowSlide = (animation, heldOrigin - origin) }
    }

    func release(duration: Double, timing: CAMediaTimingFunction) {
        guard changes.holding else { return }
        heldOrigin = nil
        changes.holding = false
        let animated = duration > 0 && view?.window != nil && !reducesMotion
        if animated {
            transition = (duration, timing)
            changes.release = (duration, .named("easeOut"))
        } else { rowSlide = nil }
        place()
    }

    func finish() {
        guard !changes.pendingRelease else { return }
        transition = nil
        guard changes.departing, let slide = rowSlide, let track = releaseTrack else {
            rowSlide = nil
            if changes.departing { place() }
            return
        }
        LoomFrameCommit.afterAnimations(on: track.layer, keys: [track.key]) { [weak self] in
            guard let self, self.rowSlide?.animation === slide.animation else { return }
            self.rowSlide = nil
            self.place()
        }
    }

    func place() {
        guard !placing else { pending = true; return }
        guard let page = view?.rustPage else { return }
        placing = true
        page.whenIdle { [weak self] in
            guard let self, let view = self.view else { return }
            defer { self.placing = false }
            for _ in 0..<2 {
                self.pending = false
                view.rustPage?.refreshPins(self)
                view.updateIfPending()
                if !self.pending { return }
            }
            DispatchQueue.main.async { [weak self] in self?.place() }
        }
    }

    func scrolled() {
        rowSlide = nil
        place()
    }
}

struct LoomRowPinFollower { weak var view: LoomView? }

extension LoomView {
    private var rowPins: LoomRowPins? { plugin(LoomRowPins.self) }

    public func pinRows(to source: LoomView?) {
        guard rowPinSource !== source else { return }
        if let old = rowPinSource {
            if let observer = rowPinObserver { old.removeScrollObserver(observer) }
            old.rowPinFollowers.removeAll { $0.view == nil || $0.view === self }
        }
        rowPinSource = source
        rowPinObserver = source?.addScrollObserver { [weak self] _ in self?.rowPins?.scrolled() }
        source?.rowPinFollowers.append(LoomRowPinFollower(view: self))
        rowPins?.sourceChanged()
    }

    public func holdRowPins() { rowPins?.hold() }

    func notePinnedRowsRendered() { rowPinFollowers.forEach { $0.view?.rowPins?.place() } }
    func notePinnedRowsGlide() { notePinnedRowsRendered() }
}
