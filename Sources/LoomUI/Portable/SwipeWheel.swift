import CLoomBridge
import Foundation
import LoomCore

struct LoomSwipeWheel<Held> {
    enum State {
        case idle, waitingForDirection(Held), tracking(translation: CGFloat, skipsNextChange: Bool), suppressingMomentum
    }
    enum Step: Equatable {
        case ignore, report, update(CGFloat)
        case end(translation: CGFloat, updates: Bool, cancelled: Bool, consumes: Bool)
    }
    private(set) var state = State.idle
    fileprivate var binding: LoomRevealState {
        switch state {
        case .idle: return .init()
        case .waitingForDirection: return .init(kind: 1, translation: 0, skip: false)
        case let .tracking(t, skip): return .init(kind: 2, translation: t, skip: skip)
        case .suppressingMomentum: return .init(kind: 3, translation: 0, skip: false)
        }
    }
    fileprivate mutating func apply(_ s: LoomRevealState) {
        switch s.kind {
        case 1: break
        case 2: state = .tracking(translation: s.translation, skipsNextChange: s.skip)
        case 3: state = .suppressingMomentum
        default: state = .idle
        }
    }
    var isTracking: Bool { if case .tracking = state { return true }; return false }
    static func isVertical(dx: CGFloat, dy: CGFloat) -> Bool { dy != 0 && abs(dy) >= abs(dx) }
    static func canStart(dx: CGFloat, dy: CGFloat, needsHorizontal: Bool) -> Bool {
        !needsHorizontal || LoomSwipeStart.isSideways(dx: dx, dy: dy)
    }
    static func direction(dx: CGFloat, dy: CGFloat, phase: LoomEventPhase) -> CGFloat? {
        guard phase == .began || phase == .changed, abs(dx) > abs(dy) else { return nil }
        return dx > 0 ? 1 : -1
    }
    mutating func reset() { state = .idle }
    mutating func consumesMomentum(_ momentum: LoomEventPhase) -> Bool {
        switch state {
        case .tracking: return true
        case .suppressingMomentum:
            if momentum.contains(.ended) || momentum.contains(.cancelled) { state = .idle }
            return true
        case .idle, .waitingForDirection: return false
        }
    }
    mutating func track(_ phase: LoomEventPhase, dx: CGFloat, needsHorizontal: Bool) -> Step? {
        guard case let .tracking(translation, skipsNextChange) = state else { return nil }
        switch phase {
        case .changed:
            let next = skipsNextChange ? translation : translation + dx
            state = .tracking(translation: next, skipsNextChange: false)
            return .update(next)
        case .stationary: return .report
        case .ended, .cancelled:
            let delta = !needsHorizontal && phase == .ended ? dx : 0
            state = needsHorizontal ? .idle : .suppressingMomentum
            return .end(translation: translation + delta, updates: delta != 0, cancelled: !needsHorizontal && phase == .cancelled, consumes: !needsHorizontal)
        default: return .ignore
        }
    }
    mutating func hold(_ held: Held) { state = .waitingForDirection(held) }
    mutating func begin(dx: CGFloat, needsHorizontal: Bool) -> CGFloat? {
        state = .tracking(translation: needsHorizontal ? 0 : dx, skipsNextChange: needsHorizontal)
        return needsHorizontal ? nil : dx
    }
    mutating func release() -> Held? {
        guard case let .waitingForDirection(held) = state else { return nil }
        state = .idle; return held
    }
}

protocol LoomSwipeWheelHost: AnyObject {
    associatedtype WheelEvent
    associatedtype HeldWheelEvent
    var revealWheel: LoomSwipeWheel<HeldWheelEvent> { get set }
    var revealWheelCandidate: Element? { get set }
    var requiresHorizontalRevealStart: Bool { get }
    var allowsRevealDirection: ((CGFloat) -> Bool)? { get }
    var isRevealScrollInverted: Bool { get }
    var isRevealActive: Bool { get }
    var isRevealOpen: Bool { get }
    var revealedElement: Element? { get }
    func revealScrollDelta(_ event: WheelEvent) -> CGPoint
    func heldRevealScroll(_ event: WheelEvent, at point: CGPoint) -> HeldWheelEvent
    func revealElement(at point: CGPoint) -> Element?
    func beginReveal(_ element: Element, direction: CGFloat) -> Bool
    func updateReveal(translation: CGFloat, velocity: CGFloat?)
    func endReveal(translation: CGFloat, velocity: CGFloat?, cancelled: Bool)
    func closeReveal(animated: Bool)
    func revealScrollStarted()
    func claimRevealScroll(_ event: WheelEvent)
    func replayRevealScroll(_ held: HeldWheelEvent)
}

extension LoomSwipeWheelHost {
    func revealScrollWheel(_ event: WheelEvent, phase: LoomEventPhase, momentum: LoomEventPhase, at point: CGPoint?) -> Bool {
        if loomRustControls {
            let d = revealScrollDelta(event)
            let input = LoomRevealInput(state: revealWheel.binding, phase: UInt64(phase.rawValue), momentum: UInt64(momentum.rawValue), dx: d.x, dy: d.y,
                                        horizontal: requiresHorizontalRevealStart, inverted: isRevealScrollInverted, pointed: point != nil)
            let probe = loom_reveal_probe(input)
            if probe.close_first { closeReveal(animated: true) }
            let row = probe.hit ? point.flatMap { revealElement(at: $0) } : revealWheelCandidate
            let r = loom_reveal_turn(input, row != nil, row?.rightToLeft ?? false, row === revealedElement, isRevealActive, isRevealOpen)
            if probe.replace { revealWheelCandidate = row }
            if !r.keep { revealWheelCandidate = nil }
            if r.direction != 0 {
                guard let row, r.check == 0 || allowsRevealDirection?(r.check) != false, beginReveal(row, direction: r.direction) else { revealWheel.reset(); return false }
                revealScrollStarted()
            }
            if r.hold, let point { revealWheel.hold(heldRevealScroll(event, at: point)) }
            if r.replay, let held = revealWheel.release() { replayRevealScroll(held) }
            revealWheel.apply(r.state)
            if r.update { updateReveal(translation: r.translation, velocity: nil) }
            if r.end { endReveal(translation: r.translation, velocity: nil, cancelled: r.cancel) }
            if r.claim { claimRevealScroll(event) }
            if r.close { closeReveal(animated: true) }
            return r.used
        }
        if !momentum.isEmpty { return revealWheel.consumesMomentum(momentum) }
        if phase == .mayBegin { return !requiresHorizontalRevealStart && point.flatMap { revealElement(at: $0) } != nil }
        let delta = revealScrollDelta(event), dy = delta.y, dx = isRevealScrollInverted ? delta.x : -delta.x
        if phase == .began {
            if revealWheel.isTracking { closeReveal(animated: true) }
            revealWheel.reset()
            let canStart = LoomSwipeWheel<HeldWheelEvent>.canStart(dx: dx, dy: dy, needsHorizontal: requiresHorizontalRevealStart)
            revealWheelCandidate = canStart ? point.flatMap { revealElement(at: $0) } : nil
        } else if let step = revealWheel.track(phase, dx: dx, needsHorizontal: requiresHorizontalRevealStart) {
            switch step {
            case .ignore: break
            case .report: claimRevealScroll(event)
            case let .update(translation): updateReveal(translation: translation, velocity: nil); claimRevealScroll(event)
            case let .end(translation, updates, cancelled, consumes):
                if updates { updateReveal(translation: translation, velocity: nil) }
                endReveal(translation: translation, velocity: nil, cancelled: cancelled)
                return consumes
            }
            return true
        }
        if requiresHorizontalRevealStart, phase == .ended || phase == .cancelled { return false }
        guard isRevealActive || revealWheelCandidate != nil else { return false }
        let vertical = LoomSwipeWheel<HeldWheelEvent>.isVertical(dx: dx, dy: dy)
        guard let row = revealWheelCandidate else {
            if vertical && isRevealOpen { closeReveal(animated: true) }
            return false
        }
        if dx == 0 && dy == 0 {
            if phase == .began, let point {
                revealWheel.hold(heldRevealScroll(event, at: point)); return true
            }
            if phase == .changed || phase == .stationary { return true }
        }
        revealWheelCandidate = nil
        if let direction = LoomSwipeWheel<HeldWheelEvent>.direction(dx: dx, dy: dy, phase: phase),
           revealedElement === row || allowsRevealDirection?(row.rightToLeft ? -direction : direction) != false,
           beginReveal(row, direction: direction) {
            revealScrollStarted()
            if let translation = revealWheel.begin(dx: dx, needsHorizontal: requiresHorizontalRevealStart) { updateReveal(translation: translation, velocity: nil) }
            claimRevealScroll(event); return true
        }
        if let held = revealWheel.release(), vertical { replayRevealScroll(held) }
        if vertical && isRevealOpen { closeReveal(animated: true) }
        return false
    }
}
