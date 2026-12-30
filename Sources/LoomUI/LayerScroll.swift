import CLoomBridge
import Foundation
import LoomCore

final class LoomLayerScrollMotion {
    static var holdsGestureRate = ProcessInfo.processInfo.environment["LOOM_GESTURE_RATE"] != "0"

    private(set) weak var view: LoomView?
    private var stopFrames: (() -> Void)?
    private weak var hovered: ScrollLayer?
    private var knobDrag: (element: Element, grabFraction: CGFloat)?
    private var pageThumbHeld = false
    var prioritizesFrames = false
    weak var touchedScroll: Element?, movedUnderPointer: Element?
    private(set) weak var moving: Element?
    private(set) weak var gliding: Element?
    private(set) var path: [Double] = []
    private var plan: LoomGlidePlan?
    private var due = Double.infinity, dueWork: DispatchWorkItem?, applied = 0.0
    var now: (() -> TimeInterval)?
    var scheduleLiveEndWork: (Double, DispatchWorkItem) -> Void = {
        DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1)
    }

    private var record = [UInt8]("LPN1".utf8) + [UInt8](repeating: 0, count: 136), answer: [UInt8] = [], heard = false

    init(view: LoomView) { self.view = view }

    deinit {
        stopFrames?()
        dueWork?.cancel()
    }

    var isMoving: Bool { stopFrames != nil }
    private var time: TimeInterval { now?() ?? LoomHostClock.now }
    var glideTime: TimeInterval { now?() ?? max(LoomHostClock.now, view?.frameClock?.frameTarget ?? 0) }

    var course: (scroll: Element, path: LoomScrollCourse)? {
        guard let e = moving else { return nil }
        if path.count == 3 {
            return glideTime < path[2] ? (e, .drag(from: CGFloat(path[0]), velocity: CGFloat(path[1]))) : nil
        }
        guard path.count == 12, glideTime < path[3] else { return nil }
        let glide = plan ?? LoomGlidePlan(at: path[0], from: CGFloat(path[1]), velocity: CGFloat(path[2]), maxY: CGFloat(path[5]), clipHeight: CGFloat(path[6]),
            bounceTop: path[7] != 0, bounceBottom: path[8] != 0, scale: CGFloat(path[9]), frames: (path[10], path[11]))
        plan = glide
        return (e, .glide(glide))
    }

    func wheel(_ event: LoomInputEvent, at p: CGPoint, scrolling target: Element?) -> Bool {
        defer { refreshHover() }
        guard let view else { return false }
        let forced = target.flatMap { view.rustPage?.instance(of: $0) }
        guard let page = view.rustPage, page.isLive, target == nil || forced != nil else {
            guard let target else { return false }
            view.scrollByUser(target, by: LoomLayerScrolling.wheelDistance(event))
            return true
        }
        let phase = event.eventPhase, momentum = event.eventMomentum, precise = event.hasPreciseScrollingDeltas
        let bounces = view.scrollElasticity != .none
        if page.hasJumps, momentum.isEmpty, phase.isEmpty || !phase.isDisjoint(with: [.began, .mayBegin]),
           let e = target ?? view.layerScrollTarget(at: p, bouncing: precise && !phase.isEmpty && bounces) { view.catchNavigation(e) }
        page.flushPendingSync()
        let raw = event.rawScrollDelta
        let flags: UInt8 = (precise ? 1 : 0) | (view.canDeferToFrames ? 2 : 0) | (Self.holdsGestureRate ? 4 : 0) | (bounces ? 8 : 0)
        var bytes: [UInt8] = []
        swap(&bytes, &record)
        var end = begin(3, flags, at: time, view, page, &bytes)
        put(UInt64(truncatingIfNeeded: phase.rawValue), 1, &bytes, &end)
        put(UInt64(truncatingIfNeeded: momentum.rawValue), 1, &bytes, &end)
        put(UInt64(truncatingIfNeeded: raw.count), 4, &bytes, &end)
        put(forced, &bytes, &end)
        put(Double(p.x), &bytes, &end)
        put(Double(p.y), &bytes, &end)
        put(Double(event.scrollingDeltaX), &bytes, &end)
        put(Double(event.scrollingDeltaY), &bytes, &end)
        put(Double(raw.x), &bytes, &end)
        put(Double(raw.y), &bytes, &end)
        put(event.timestamp, &bytes, &end)
        put(applied, &bytes, &end)
        let starts = !phase.isDisjoint(with: [.ended, .cancelled]) || isMoving && momentum.isEmpty && (!precise || phase.isEmpty)
        put(now == nil && starts ? Double(view.screenRate ?? LoomView.mainScreenRate) : -1, &bytes, &end)
        swap(&bytes, &record)
        return send(end, to: page, inFrame: false)
    }

    private func begin(_ kind: UInt8, _ flags: UInt8, at time: TimeInterval, _ view: LoomView, _ page: LoomRustPage, _ bytes: inout [UInt8]) -> Int {
        let clock = view.frameClock, slide = page.scrollSlide
        var end = 4
        put(UInt64(kind), 1, &bytes, &end)
        put(UInt64(flags | (now == nil ? 0 : 16) | (heard ? 32 : 0)), 1, &bytes, &end)
        put(slide.scroll, &bytes, &end)
        put(time, &bytes, &end)
        put(clock?.frameTarget ?? 0, &bytes, &end)
        put(clock?.framePeriod ?? 0, &bytes, &end)
        put(Double(clock?.rateDivisor ?? 0), &bytes, &end)
        put(Double(max(1, view.renderer.scale)), &bytes, &end)
        put(slide.distance, &bytes, &end)
        return end
    }

    private func put(_ bits: UInt64, _ size: Int, _ bytes: inout [UInt8], _ end: inout Int) {
        for index in 0 ..< size { bytes[end + index] = UInt8(truncatingIfNeeded: bits >> (8 * index)) }
        end += size
    }

    private func put(_ instance: Int?, _ bytes: inout [UInt8], _ end: inout Int) { put(instance.map { UInt64($0) } ?? UInt64(UInt32.max), 4, &bytes, &end) }
    private func put(_ number: Double, _ bytes: inout [UInt8], _ end: inout Int) { put(number.bitPattern, 8, &bytes, &end) }

    func tick(_: Double) { frame(at: time) }

    private func frame(at time: TimeInterval) {
        defer { refreshHover() }
        guard let view, let page = view.rustPage, page.isLive else { return stop() }
        var bytes: [UInt8] = []
        swap(&bytes, &record)
        let end = begin(10, 0, at: time, view, page, &bytes)
        swap(&bytes, &record)
        _ = send(end, to: page, inFrame: true)
    }

    private func send(_ length: Int, to rows: LoomRustPage, inFrame: Bool) -> Bool {
        guard let view, let page = rows.handle else { return false }
        let result = page.use { loom_page_input($0, record, length) }
        guard result.state == LOOM_BRIDGE_DONE else {
            heard = false
            return false
        }
        guard result.length > 0 else { return true }
        heard = false
        defer { _ = loom_bridge_free(result.id) }
        if answer.count < result.length { answer = [UInt8](repeating: 0, count: max(result.length, 256)) }
        guard loom_bridge_read(result.id, &answer, result.length) else { return false }
        var reader = LoomRustReader(answer, count: result.length)
        guard let consumed = reader.byte(), let flags = reader.byte(), let due = reader.double(),
              let touched = reader.integer(4), let events = reader.count() else { return false }
        var live = reader, starts = false
        for _ in 0..<events {
            guard reader.integer(4) != nil, let kind = reader.byte() else { return false }
            starts = starts || kind & 1 != 0
        }
        guard let moves = reader.count() else { return false }
        var moved = reader
        guard reader.slice(moves * 13) != nil else { return false }
        heard = true
        if flags & 6 == 0 {
            (moving, gliding, plan) = (nil, nil, nil)
            path.removeAll(keepingCapacity: true)
        } else if flags & 32 == 0, let instance = reader.integer(4) {
            (moving, plan) = (rows.scrollElement(Int(instance)), nil)
            gliding = flags & 4 != 0 ? moving : nil
            path.removeAll(keepingCapacity: true)
            while let value = reader.double() { path.append(value) }
        }
        LoomTraceClock.glideActive = gliding != nil
        if flags & 16 != 0 || touched == UInt64(UInt32.max) { touchedScroll = rows.scrollElement(Int(touched)) }
        func report() {
            for _ in 0..<events {
                guard let instance = live.integer(4), let kind = live.byte(), let e = rows.scrollElement(Int(instance)) else { continue }
                view.notifyLiveScroll(e, started: kind & 1 != 0, gesture: kind & 2 != 0)
            }
        }
        func move() {
            if moves > 0 { view.restSwiftScrolls() }
            for _ in 0..<moves {
                guard let instance = moved.integer(4), let offset = moved.double(), let user = moved.byte(), let e = rows.scrollElement(Int(instance)) else { continue }
                if offset < 0 || offset > Double(e.maxScrollOffset) { e.elasticOffsets = true }
                e.settleScroll(at: CGFloat(offset))
                view.scrollMotionStep = true
                view.applyScroll(e)
                view.scrollMotionStep = false
                if user != 0 {
                    rows.cancelRevealFlash()
                    view.cancelPendingMinimalReveal()
                }
                movedUnderPointer = e
                view.scrollBar(of: e)?.flashIndicator()
            }
        }
        func apply() {
            if starts { report() }
            move()
            if !starts { report() }
        }
        if inFrame {
            LoomFrameCommit.tick(active: moves > 0, apply)
        } else if events > 0 || moves > 0 {
            let clock = view.frameClock, started = moves > 0 && clock?.paces == true ? LoomHostClock.now : 0
            LoomFrameCommit.frame(bracket: moves > 0, apply)
            if started > 0 { clock?.noteWork(LoomHostClock.now - started) }
        }
        if events > 0 || moves > 0 { applied = time }
        if flags & 8 != 0 { view.renderer.updatePostponedImages() }
        if flags & 1 == 0 { stop() }
        else if stopFrames == nil { stopFrames = view.loomScrollFrames { [weak self] dt in self?.tick(dt) } }
        schedule(due)
        return consumed != 0
    }

    private func stop() {
        heard = false
        stopFrames?()
        stopFrames = nil
    }

    private func schedule(_ next: TimeInterval) {
        guard next != due else { return }
        dueWork?.cancel()
        (due, dueWork) = (next, nil)
        guard next.isFinite else { return }
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            due = .infinity
            frame(at: max(time, next))
        }
        dueWork = work
        scheduleLiveEndWork(max(0, next - time), work)
    }

    private func refreshHover() {
        guard let e = movedUnderPointer, !isMoving || !prioritizesFrames else { return }
        movedUnderPointer = nil; view?.refreshHover(scrolled: e)
    }

    func release(_ e: Element) {
        guard moving === e else { return }
        heard = false
        (moving, gliding, plan) = (nil, nil, nil)
        LoomTraceClock.glideActive = false
    }

    func yield(_ e: Element, toEdge edge: CGFloat) {
        guard let view, e.overscroll * edge <= 0 else { return }
        view.releaseHeldPositionForNavigation(e)
        guard e.overscroll != 0 else { return }
        e.settleScroll(at: e.scrollPosition - e.overscroll)
        view.scrollMotionStep = true
        view.applyScroll(e)
        view.scrollMotionStep = false
    }

    func yieldTouch() { touchedScroll = nil }

    private func scroller(_ e: Element, in view: LoomView) -> LoomScrollTrack? {
        guard view.rustScrollSurface, loom_wheel_track(e.kind == .hscroll, e.style.scrollIndicators) else { return nil }
        return LoomScrollTrack(width: e.frame.width, height: e.frame.height, contentHeight: e.contentSize.height, scrollerInsets: e.styleScrollerInsets ?? (view.scrollerInsets.top, view.scrollerInsets.bottom),
            chromeInsets: (e.contentInsetTop, e.contentInsetBottom), style: LoomScrollIndicator.style, minimumTrack: LoomScroller.shortest)
    }

    private func scrollerTarget(at p: CGPoint) -> (Element, ScrollLayer?, LoomScrollTrack, CGRect)? {
        guard let view, let e = view.layerScrollTarget(at: p), let track = scroller(e, in: view) else { return nil }
        let r = view.rect(of: e)
        guard track.contains(CGPoint(x: p.x - r.minX, y: p.y - r.minY), at: e.scrollPosition) else { return nil }
        return (e, view.scrollBar(of: e), track, r)
    }

    func hover(at p: CGPoint?) {
        guard knobDrag == nil, !pageThumbHeld else { return }
        let target = p.flatMap { scrollerTarget(at: $0)?.1 }
        guard hovered !== target else { return }
        hovered?.setIndicatorExpanded(false); target?.setIndicatorExpanded(true)
        hovered = target
    }

    func trackPageThumb(at p: CGPoint, phase: Int) {
        if phase == 0 { hover(at: p); pageThumbHeld = true }
        if phase == 1 || phase == 7 {
            pageThumbHeld = false; hovered?.flashIndicator()
            hover(at: phase == 7 ? nil : p)
        } else { hovered?.showIndicator() }
    }

    func scrollerMouseDown(at p: CGPoint) -> Bool {
        guard let view, let hit = scrollerTarget(at: p) else { return false }
        let (e, l, track, r) = hit
        view.restSwiftScrolls()
        if hovered !== l { hovered?.setIndicatorExpanded(false); hovered = l }
        l?.setIndicatorExpanded(true)
        let step = loom_bar_down(track.indicator(e.scrollPosition), p.y, r.minY, max(1, l?.contentsScale ?? view.renderer.scale), LoomView.input.modifiers.contains(.option), e.pageDistance)
        if step.holds { knobDrag = (e, CGFloat(step.grab)) }
        if step.scroll { view.scroll(e, toOffset: step.offset, animated: step.animate) }
        return true
    }

    func scrollerMouseDragged(at p: CGPoint) -> Bool {
        guard let view, let drag = knobDrag else { return false }
        let e = drag.element, top = view.rect(of: e).minY
        view.restSwiftScrolls()
        guard let track = scroller(e, in: view) else { knobDrag = nil; return false }
        let offset = CGFloat(loom_bar_drag(track.indicator(e.scrollPosition), p.y, top, max(1, view.renderer.scale), drag.grabFraction))
        view.scroll(e, toOffset: offset, animated: false)
        view.scrollBar(of: e)?.showIndicator()
        return true
    }

    func scrollerMouseUp(at p: CGPoint) -> Bool {
        guard let drag = knobDrag else { return false }
        knobDrag = nil
        view?.scrollBar(of: drag.element)?.flashIndicator()
        hover(at: p)
        return true
    }

    func keyDown(_ event: LoomInputEvent) -> Bool {
        guard let view, let name = LoomKeyNames.navigation(event.keyCode), let e = view.layerScrollTarget(at: nil),
              let step = LoomFocusedControlKey.scrollStep(for: name, back: event.eventModifiers.contains(.shift), page: e.pageDistance) else { return false }
        view.restSwiftScrolls()
        let target = CGFloat(loom_scroll_shown(e.scrollPosition, step, e.maxScrollOffset))
        view.scroll(e, toOffset: target, animated: !event.isARepeat)
        view.scrollBar(of: e)?.flashIndicator()
        return true
    }
}

extension LoomView {
    public var prioritizesScrollFrames: Bool { get { layerScroll?.prioritizesFrames ?? false } set { layerScrollMotion.prioritizesFrames = newValue } }
    var rustScrollSurface: Bool { rustDeferredLayout || rustPage?.isLive == true }
    func scrollBar(of e: Element) -> ScrollLayer? {
        rustPage.flatMap { $0.isLive ? $0.scrollBars.bar(of: e) : nil }
    }
    var layerScrollMotion: LoomLayerScrollMotion {
        if let m = layerScroll { return m }
        let m = LoomLayerScrollMotion(view: self); layerScroll = m
        return m
    }

    @_spi(LoomBench) public func setGlideReplayClock(_ clock: (() -> TimeInterval)?) { layerScrollMotion.now = clock }
    @_spi(LoomBench) public func stepGlideReplay(_ interval: TimeInterval) { layerScrollMotion.tick(interval) }

    public static var glideAnimationKey: String { LoomLayerScrolling.glideKey }

    public func glidePath(of e: Element) -> LoomGlidePath? {
        rustPage.flatMap { $0.isLive ? LoomRowPins.flightPath(of: e, page: $0) : nil }
    }

    func layerScrollTarget(at p: CGPoint?, bouncing: Bool = false) -> Element? {
        if let page = rustPage, page.isLive { return page.wheelHit(p, horizontal: false, bouncing: bouncing) }
        guard p == nil else { return nil }
        return LoomFocusTraversal.firstScroll(in: runtime.root) { !$0.style.hidden } matches: { $0.kind == .scroll && $0.rendered && $0.maxScrollOffset > 0 }
    }

    public func isScrollTouched(_ e: Element) -> Bool { layerScroll?.touchedScroll === e }

    func didAutoscroll(_ e: Element) {
        scrollBar(of: e)?.flashIndicator()
    }

    func notifyLiveScroll(_ e: Element, started: Bool, gesture: Bool = true) {
        notifyGestureObservers(e, started: started, gesture: gesture)
        reportLiveScroll(e, started: started)
    }
}
