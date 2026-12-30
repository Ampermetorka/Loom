import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomLayoutPlans
import LoomNavigation

private extension LoomSplitInsets {
    init(_ insets: NSEdgeInsets) {
        self.init(top: insets.top, leading: insets.left, bottom: insets.bottom, trailing: insets.right, is_live: true)
    }
}

private extension CGRect {
    init(_ rect: LoomControlRect) { self.init(x: rect.x, y: rect.y, width: rect.width, height: rect.height) }
}

public final class LoomSplit {
    struct Entry {
        weak var pane: LoomSplitPane?
        let id: UInt64
        var slot: String { "pane:\(id)" }
    }

    private struct Docked {
        let pane: LoomSplitPane
        weak var owner: LoomSplitTrailingOwner?
    }

    public let view: LoomView
    public weak var delegate: LoomSplitDelegate?
    public var mustMinimisize = false
    public var canChangeState = true
    public var sidebarSide: LoomSplitSidebarSide = .leading { didSet { if oldValue != sidebarSide { needsLayout = true } } }
    public var collapseToSingle = false { didSet { if oldValue != collapseToSingle { needsLayout = true } } }

    public var wallpaper: LoomWallpaperMode? {
        get { view.theme.wallpaper }
        set {
            if view.theme.wallpaper != newValue { view.theme.wallpaper = newValue }
            render()
        }
    }

    public var wallpaperPhase = 0 { didSet { if oldValue != wallpaperPhase { render() } } }
    public var wallpaperInverted = false { didSet { if oldValue != wallpaperInverted { render() } } }

    public var frame: CGRect {
        get { view.frame }
        set { view.frame = newValue }
    }

    public var bounds: CGRect { view.bounds }

    public var needsLayout: Bool {
        get { view.needsLayout }
        set {
            if newValue { laidOutForFrame = false }
            view.needsLayout = newValue
        }
    }

    public var layoutTokens: [String: Int] = [:] {
        didSet {
            guard layoutTokens != oldValue else { return }
            let tokens = Array(layoutTokens), names = tokens.map { Array($0.key.utf8) }
            split.use { loom_split_tokens($0, Array(names.joined()), names.reduce(0) { $0 + $1.count }, names.map(\.count), tokens.map { Double($0.value) }, tokens.count) }
            host.roundTrailing(look().corner)
            needsLayout = true
        }
    }

    private let split: LoomBridgeObject
    private var laidOutForFrame = false
    private var isRendering = false
    private var shownWallpaper = Value.null
    private(set) var entries: [Entry] = []
    private var fixedPanes = LoomWeakSet<AnyObject>()
    private var docked: [UInt64: Docked] = [:]
    private var names: UInt64 = 0
    private var plan = LoomSplitPlan()
    private var acts: [LoomSplitAct] = []
    private weak var trailingPage: LoomView?
    private weak var trailingOwner: LoomSplitTrailingOwner?
    private var trailingFocus: LoomFocusReturn?
    private(set) var clock: LoomFrameClock?
    let host = Host()
    var clockNow: (() -> TimeInterval)?

    public init(frame frameRect: CGRect) {
        guard let split = try? LoomBridgeObject(loom_split_new()) else { preconditionFailure("No room for a split") }
        self.split = split
        view = LoomView(document: LoomPlans.split, frame: frameRect, media: { [weak host] element, _ in host?.split?.slot(element.style.image) }, trust: .app)
        host.split = self
        configureHost(corner: look().corner)
        view.onHostLayout = { [weak self] in
            guard let self, !self.isRendering else { return }
            if self.laidOutForFrame {
                self.laidOutForFrame = false
                return
            }
            self.layout()
        }
        view.onFrameSizeChange = { [weak self] _, _ in
            guard let self else { return }
            self.layout()
            self.laidOutForFrame = true
        }
        view.onEmit = { [weak self] name, arguments in self?.handle(name, arguments) }
        view.onWindowChange = { [weak self] change in
            guard case .attachment = change, self?.isAnimating == true else { return }
            self?.clock?.refresh()
        }
        LoomView.liveSplits.insert(self)
    }

    private func ask(_ kind: UInt32, _ pane: UInt64 = 0, _ fill: (inout LoomSplitAsk) -> Void = { _ in }) -> [LoomSplitAct] {
        var ask = LoomSplitAsk()
        (ask.kind, ask.pane) = (kind, pane)
        fill(&ask)
        let host = LoomSplitHost(
            width: frame.width, height: frame.height, now: clockNow?() ?? LoomHostClock.now, folds: mustMinimisize, changes: canChangeState,
            hides_list: collapseToSingle, list_trails: sidebarSide == .trailing, right_to_left: rightToLeft, resizes: view.inLiveResize,
            reduces_motion: Host.reducesMotion, has_window: window != nil, is_shown: animationsVisible, awaits_layout: needsLayout, has_owner: trailingOwner != nil)
        let panes = entries.map { $0.pane.map { LoomSplitInsets($0.splitPaneInsets) } ?? LoomSplitInsets() }
        return split.use {
            plan = loom_split_tell($0, host, ask, panes, panes.count)
            var acts = [LoomSplitAct](repeating: LoomSplitAct(), count: plan.act_count)
            return loom_split_acts($0, &acts, acts.count) ? acts : []
        }
    }

    private func look() -> LoomSplitPlan {
        acts += ask(LOOM_SPLIT_ASK_LOOK)
        return plan
    }

    private func tell(_ kind: UInt32, _ pane: UInt64 = 0, _ fill: (inout LoomSplitAsk) -> Void = { _ in }) {
        acts += ask(kind, pane, fill)
        carry()
    }

    public var isAutoMinimisize: Bool { plan.is_automatic }
    public var isFolding: Bool { plan.is_folding }
    public var fixedPaneCount: Int { look().fixed_count }
    public var fixedLeadingWidth: CGFloat { look().fixed_width }
    var isAnimating: Bool { plan.is_animating }
    var isHandleActive: Bool { plan.has_handle }
    var handleFrame: CGRect { CGRect(plan.handle) }
    var trailingSlot: CGRect? { plan.has_slot ? CGRect(plan.slot) : nil }
    var backdropFrame: CGRect? { plan.has_backdrop ? CGRect(plan.backdrop) : nil }

    public var state: LoomSplitState {
        get { LoomSplitState(rawValue: Int(plan.mode)) ?? .none }
        set { tell(LOOM_SPLIT_ASK_MODE) { $0.mode = Int64(newValue.rawValue) } }
    }

    public var panes: [LoomSplitPane] {
        let panes = entries.compactMap(\.pane)
        guard let docked = docked[plan.docked]?.pane, !panes.contains(where: { $0 === docked }) else { return panes }
        return panes + [docked]
    }

    private func carry() { while !acts.isEmpty { carry(acts.removeFirst()) } }

    private func carry(_ act: LoomSplitAct) {
        let pane = docked[act.pane]?.pane
        switch act.kind {
        case LOOM_SPLIT_NOTICE: delegate?.splitViewDidNeedSwapToLayout(state: state)
        case LOOM_SPLIT_LAYOUT: needsLayout = true
        case LOOM_SPLIT_RUN: runClock()
        case LOOM_SPLIT_REST: clock = nil
        case LOOM_SPLIT_BEGIN_RESIZE: host.beginHandleLiveResize(in: view)
        case LOOM_SPLIT_END_RESIZE: host.endHandleLiveResize(windowResizes: view.inLiveResize)
        case LOOM_SPLIT_OWN: own(docked[act.pane]?.owner)
        case LOOM_SPLIT_WILL_APPEAR: pane?.splitPaneWillAppear(act.animated)
        case LOOM_SPLIT_DID_APPEAR: pane?.splitPaneDidAppear(act.animated)
        case LOOM_SPLIT_WILL_DISAPPEAR: pane?.splitPaneWillDisappear(act.animated)
        case LOOM_SPLIT_DID_DISAPPEAR: pane?.splitPaneDidDisappear(act.animated)
        case LOOM_SPLIT_UNMOUNT: if let pane, inTrailing(pane) { unmount(pane, act) }
        case LOOM_SPLIT_RAISE: if let pane { raise(pane) }
        case LOOM_SPLIT_RESUME: acts += ask(LOOM_SPLIT_ASK_RESUME) { $0.docked = facts }
        case LOOM_SPLIT_SHIFT: if let pane, inTrailing(pane) { place(pane.splitPaneView, host.trailingContainer.bounds.offsetBy(dx: act.leading, dy: 0)) }
        case LOOM_SPLIT_HOST:
            trailingPage = trailingOwner?.splitTrailingHost(reservedWidth: act.is_on ? act.leading : nil)
            if act.is_on, act.docks, trailingPage == nil { _ = trailingOwner?.splitTrailingHost(reservedWidth: nil) }
        case LOOM_SPLIT_SLOT:
            guard let pane = entry(act.pane) else { return }
            pane.splitPaneSetSlot(leading: act.leading, trailing: act.trailing, relayout: pane.splitPaneView.frame.size == CGRect(act.frame).size)
        case LOOM_SPLIT_OVERLAY: pane?.splitPaneSetOverlayMode(act.is_on)
        case LOOM_SPLIT_DOCK: if let pane { dock(pane, in: act.is_on ? trailingPage : nil) }
        case LOOM_SPLIT_DRAW: draw(act)
        case LOOM_SPLIT_PLACE:
            guard let pane = entry(act.pane), pane.splitPaneIsLoaded, pane.splitPaneView.superview === view else { return }
            place(pane.splitPaneView, CGRect(act.frame))
        case LOOM_SPLIT_PLACE_DOCK: if host.trailingContainer.superview?.isDescendant(of: view) == true { place(host.trailingContainer, CGRect(act.frame)) }
        case LOOM_SPLIT_HOLD:
            place(host.trailingContainer, CGRect(act.frame))
            guard let trailingPage, host.trailingContainer.superview !== trailingPage else { return }
            host.trailingContainer.removeFromSuperview()
            trailingPage.addSubview(host.trailingContainer)
        case LOOM_SPLIT_MOUNT: if let pane { mount(pane, CGRect(act.frame)) }
        case LOOM_SPLIT_CURSOR: showResizeCursor()
        case LOOM_SPLIT_RESIZE: delegate?.splitViewShouldResize(at: CGPoint(x: act.frame.x, y: act.frame.y))
        case LOOM_SPLIT_FOLD: slide(animated: true, folds: true, act.is_on ? needMinimisize : needFullsize)
        case LOOM_SPLIT_RELEASE: delegate?.splitViewDidEndResize()
        case LOOM_SPLIT_FORGET: docked[act.pane] = nil
        default: break
        }
    }

    private func entry(_ id: UInt64) -> LoomSplitPane? { entries.first { $0.id == id }?.pane }

    private func render() { tell(LOOM_SPLIT_ASK_DRAW) }

    private func draw(_ act: LoomSplitAct) {
        let wallpaper = view.theme.wallpaper == nil ? Value.null : .record(["phase": .int(wallpaperPhase), "invert": .bool(wallpaperInverted)])
        guard act.changed || wallpaper != shownWallpaper else { return }
        if act.changed {
            let handle = [act.frame.x, act.frame.y, act.frame.width, act.frame.height]
            view.runtime.set("view", .record([
                "panes": .list(entries.enumerated().compactMap { $1.pane == nil ? nil : .record(["slot": .string($1.slot), "z": .int(-$0)]) }),
                "handle": act.has_handle ? .list(handle.map(Value.double)) : .null,
                "backdrop": act.has_backdrop ? .record(["x": .double(act.leading), "alpha": .double(act.trailing)]) : .null,
                "trailing": .bool(act.docks)]))
        }
        shownWallpaper = wallpaper
        view.runtime.set("wallpaper", wallpaper)
        let waits = view.needsLayout
        isRendering = true
        view.updateNow()
        isRendering = false
        if waits { view.needsLayout = true }
    }

    public func add(pane: LoomSplitPane, proportion: LoomSplitProportion) {
        insert(pane: pane, proportion: proportion, at: entries.count)
    }

    public func insert(pane: LoomSplitPane, proportion: LoomSplitProportion, at index: Int) {
        let insets = pane.splitPaneInsets, index = Swift.max(0, Swift.min(index, entries.count))
        pane.splitPanePrepare(frame: CGRect(x: insets.left, y: insets.top, width: Swift.max(0, proportion.min - insets.left - insets.right), height: Swift.max(0, frame.height - insets.top - insets.bottom)))
        names += 1
        entries.insert(Entry(pane: pane, id: names), at: index)
        tell(LOOM_SPLIT_ASK_INSERT, names) {
            ($0.index, $0.min, $0.max) = (index, proportion.min, proportion.max)
            ($0.frame, $0.is_on) = (LoomControlRect(pane.splitPaneView.frame), fixedPanes.contains(pane))
        }
        pane.splitPaneWillAppear(false)
        LoomView.windowBridge.keepingFront(index < entries.count - 1 ? view.window : nil) { pane.splitPaneDidAppear(false) }
        needsLayout = true
    }

    public func remove(pane: LoomSplitPane) {
        pane.splitPaneWillDisappear(false)
        if let index = entries.firstIndex(where: { $0.pane === pane }) { tell(LOOM_SPLIT_ASK_REMOVE, entries.remove(at: index).id) }
        pane.splitPaneDidDisappear(false)
        needsLayout = true
    }

    public func contains(pane: LoomSplitPane) -> Bool { entries.contains { $0.pane === pane } }

    private func change(_ pane: LoomSplitPane, _ kind: UInt32, _ fill: (inout LoomSplitAsk) -> Void) {
        if let entry = entries.first(where: { $0.pane === pane }) { tell(kind, entry.id, fill) }
        needsLayout = true
    }

    public func setFixed(pane: LoomSplitPane, fixed: Bool) {
        if fixed { fixedPanes.insert(pane) } else { fixedPanes.remove(pane) }
        change(pane, LOOM_SPLIT_ASK_FIX) { $0.is_on = fixed }
    }

    public func setSidebarAccessory(pane: LoomSplitPane, side: LoomSplitSidebarSide, width: CGFloat, collapsedWidth: CGFloat) {
        change(pane, LOOM_SPLIT_ASK_ACCESSORY) {
            fixedPanes.insert(pane)
            ($0.is_on, $0.min, $0.collapsed_width) = (side == .trailing, width, collapsedWidth)
        }
    }

    public func updateStartSize(size: CGSize, pane: LoomSplitPane) { change(pane, LOOM_SPLIT_ASK_PROPORTION) { ($0.min, $0.max) = (size.width, size.height) } }

    public func setProportion(_ proportion: LoomSplitProportion, state: LoomSplitState) {
        tell(LOOM_SPLIT_ASK_RANGE) { ($0.mode, $0.min, $0.max) = (Int64(state.rawValue), proportion.min, proportion.max) }
    }

    public func needFullsize() { fold(false) }

    public func needMinimisize() { fold(true) }

    private func fold(_ folds: Bool) {
        mustMinimisize = folds
        tell(LOOM_SPLIT_ASK_FOLD)
    }

    public func applySidebarSide(_ side: LoomSplitSidebarSide, animated: Bool) {
        guard side != sidebarSide else { return }
        updateSidebarLayout(animated: animated) { sidebarSide = side }
    }

    public func updateSidebarLayout(animated: Bool, _ update: () -> Void) { slide(animated: animated, folds: isFolding, update) }

    private func slide(animated: Bool, folds: Bool, _ update: () -> Void) {
        tell(LOOM_SPLIT_ASK_SLIDE) { ($0.animated, $0.is_on) = (animated, folds) }
        update()
        needsLayout = true
        layoutSubtreeIfNeeded()
        tell(LOOM_SPLIT_ASK_BEGIN_SLIDE)
    }

    public func layout() {
        for phase in [LOOM_SPLIT_ASK_FOLLOW_WIDTH, LOOM_SPLIT_ASK_FOLLOW_PANES, LOOM_SPLIT_ASK_ARRANGE] { tell(phase) }
    }

    private func dock(_ pane: LoomSplitPane, in page: LoomView?) {
        let size = (page ?? view).bounds.size, top = trailingOwner?.splitOwnerNavigationMinY ?? 0
        host.trailingContainer.autoresizingMask = page == nil ? [] : rightToLeft ? [.maxXMargin, .height] : [.minXMargin, .height]
        acts.insert(contentsOf: ask(LOOM_SPLIT_ASK_DOCK) {
            $0.frame = LoomControlRect(x: 0, y: top, width: size.width, height: size.height)
            ($0.insets, $0.is_on) = (LoomSplitInsets(pane.splitPaneInsets), page == nil)
        }, at: 0)
    }

    private func mount(_ pane: LoomSplitPane, _ frame: CGRect) {
        if !pane.splitPaneIsLoaded { pane.splitPanePrepare(frame: frame) }
        guard !inTrailing(pane) else { return }
        pane.splitPaneView.frame = host.trailingContainer.bounds
        pane.splitPaneWillAppear(false)
        host.trailingContainer.addSubview(pane.splitPaneView)
        pane.splitPaneDidAppear(false)
        returnFocus(to: pane.splitPaneView)
    }

    private func returnFocus(to paneView: LoomPlatformView) {
        let focus = trailingFocus
        trailingFocus = nil
        guard let window, window.focusTarget == nil || window.focusTarget === window,
              let target = focus?.target(in: window, allowing: { $0.isInside(paneView) }) else { return }
        window.makeFirstResponder(target)
    }

    private func unmount(_ pane: LoomSplitPane, _ act: LoomSplitAct) {
        if act.is_current, let window {
            let focus = LoomFocusReturn(window.focusTarget, host: window.focusedHost)
            trailingFocus = focus.isField(of: host.trailingContainer) ? focus : nil
        }
        if act.leaves { pane.splitPaneWillDisappear(false) }
        pane.splitPaneView.removeFromSuperview()
        if !act.silent { pane.splitPaneDidDisappear(act.animated) }
        if act.empties { host.trailingContainer.removeFromSuperview() }
    }

    private func own(_ owner: LoomSplitTrailingOwner?) {
        guard trailingOwner !== owner else { return }
        _ = trailingOwner?.splitTrailingHost(reservedWidth: nil)
        trailingOwner = owner
    }

    private func raise(_ pane: LoomSplitPane) {
        host.trailingContainer.addSubview(pane.splitPaneView, positioned: .above, relativeTo: nil)
        if let current = docked[plan.current]?.pane { current.splitPaneView.layoutSubtreeIfNeeded() }
    }

    func inHandle(_ point: CGPoint) -> Bool { isHandleActive && handleFrame.contains(point) }

    private func handle(_ name: String, _ arguments: [Value]) {
        switch name {
        case "dismiss": docked[plan.current]?.pane.splitPaneDismissOverlay()
        case "drag" where arguments.count >= 6 && !arguments[0].isTruthy:
            let numbers = arguments[2...5].map { $0.asFiniteDouble ?? 0 }, allowed = delegate?.splitViewIsCanMinimisize() == true
            tell(LOOM_SPLIT_ASK_DRAG) {
                $0.frame = LoomControlRect(x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3])
                ($0.animated, $0.is_on) = (arguments[1].isTruthy, allowed)
            }
        case "release", "drag" where arguments.count >= 6: tell(LOOM_SPLIT_ASK_RELEASE)
        default: break
        }
    }

    public func setTrailing(pane: LoomSplitPane?, width: CGFloat, minimumLeadingWidth: CGFloat, animated: Bool = false, overlayWhenNarrow: Bool = false, replacementIsPop: Bool = false, owner: LoomSplitTrailingOwner? = nil) {
        if pane !== docked[plan.current]?.pane || owner !== trailingOwner { trailingFocus = nil }
        carry()
        let id = pane.map { pane in docked.first { $0.value.pane === pane }?.key ?? names + 1 } ?? 0
        names = Swift.max(names, id)
        docked[id] = pane.map { Docked(pane: $0, owner: owner) }
        tell(LOOM_SPLIT_ASK_REQUEST, id) {
            $0.request = LoomSplitRequest(width: width, content_minimum: minimumLeadingWidth, animated: animated, floats: overlayWhenNarrow, is_pop: replacementIsPop)
            $0.docked = facts
        }
    }

    private var facts: LoomSplitDocked {
        let current = docked[plan.current]?.pane, isDocked = current.map(inTrailing) == true
        return LoomSplitDocked(
            is_covered: trailingOwner?.splitOwnerIsCovered == true && host.trailingContainer.superview != nil, has_current: isDocked,
            sees_current: isDocked && current?.splitPaneView.visibleRect.isEmpty == false)
    }

    public func canShowTrailing(width: CGFloat, minimumLeadingWidth: CGFloat) -> Bool {
        split.use { loom_split_can_show($0, width, minimumLeadingWidth) }
    }

    private func runClock() {
        guard clock == nil else { return }
        clock = LoomFrameClock(view: view)
        _ = clock?.add(maxFps: 0) { [weak self] _ in self?.stepAnimations() }
    }

    func stepAnimations() { tell(LOOM_SPLIT_ASK_STEP) }
}

extension LoomSplit {
    public func setFrameSize(_ newSize: CGSize) {
        view.setFrameSize(CGSize(width: Swift.max(0, newSize.width), height: Swift.max(0, newSize.height)))
    }

    public static func owning(_ pane: LoomSplitPane) -> LoomSplit? {
        guard pane.splitPaneIsLoaded, let host = pane.splitPaneView.superview, let split = hosting(host), split.contains(pane: pane) else { return nil }
        return split
    }

    public static func hosting(_ view: LoomPlatformView) -> LoomSplit? {
        LoomView.liveSplits.live.first { $0.view === view }
    }

    private func slot(_ name: String) -> LoomNativeControl? {
        name == "trailing" ? LoomSplitSlot(host.trailingContainer) : entries.first { $0.slot == name }?.pane?.splitPaneSlot
    }

    private func inTrailing(_ pane: LoomSplitPane) -> Bool {
        pane.splitPaneIsLoaded && pane.splitPaneView.superview === host.trailingContainer
    }

    private func place(_ paneView: LoomPlatformView, _ rect: CGRect) {
        let current = paneView.frame
        if current.size == rect.size {
            if current.origin != rect.origin {
                paneView.setFrameOrigin(rect.origin)
            }
        } else {
            paneView.frame = rect
        }
    }

    var resizeCursor: LoomSplitCursor {
        let plan = look()
        return delegate?.splitResizeCursor(at: CGPoint(x: plan.resize_x, y: plan.resize_y)) ?? ((state == .minimisize) == plan.list_on_right ? Host.leftCursor : Host.rightCursor)
    }

    final class Host {
        weak var split: LoomSplit?
        let trailingContainer = LoomPlatformView(frame: .zero)
        var explicitRightToLeft: Bool?
        var endResize: (() -> Void)?

        func endHandleLiveResize(windowResizes: Bool) {
            let end = endResize
            endResize = nil
            if !windowResizes { end?() }
        }
    }

    var rightToLeft: Bool { host.explicitRightToLeft ?? LoomView.interfaceRightToLeft }

    public var isHidden: Bool {
        get { view.isHidden }
        set { view.isHidden = newValue }
    }

    public func layoutSubtreeIfNeeded() {
        view.layoutSubtreeIfNeeded()
    }

    var window: LoomPlatformWindow? { view.window }

    private func configureHost(corner: CGFloat) {
        view.adoptLayer(true)
        view.backgroundToken = "clear"
        view.showOverflow()
        view.autoresizesSubviews = false
        view.autoresizingMask = [.width, .height]
        view.acceptsFocus = false
        view.nativesFollowPaintOrder = true
        host.trailingContainer.adoptLayer(true)
        host.roundTrailing(corner)
        host.trailingContainer.smoothCorners()
        host.trailingContainer.autoresizingMask = [.minXMargin, .height]
        configurePlatformHost()
    }

    func hoverCursor(at point: CGPoint) -> LoomSplitCursor? {
        inHandle(point) && delegate?.splitViewIsCanMinimisize() == true ? resizeCursor : nil
    }

    var animationsVisible: Bool {
        guard clockNow == nil else { return true }
        guard let window else { return false }
        return LoomFrameClock.assumeVisible || (Host.isShowing(window) && !window.isMiniaturized && !view.isHiddenOrHasHiddenAncestor && !bounds.isEmpty)
    }
}

#if DEBUG
extension LoomSplitSidebarSide {
    public init(document: Document?) {
        self = document?.meta["layout"]?.asString.flatMap(Self.init(rawValue:)) ?? .leading
    }
}
#endif
