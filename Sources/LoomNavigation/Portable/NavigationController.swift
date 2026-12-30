import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

public final class LoomNavigationController<Screen: AnyObject> {
    public let stage: LoomNavigationStage
    public private(set) var screens: [Screen]
    public private(set) var displayed: Screen
    public var previous: Screen? { screens.dropLast().last }
    private var isLocked = false
    public var locked: Bool {
        get { isLocked }
        set {
            loom_stack_lock(stack, newValue)
            read()
        }
    }
    private let swipe = LoomSwipeBack()
    private var interaction: (active: LoomPage<LoomHost>, previous: LoomPage<LoomHost>)? {
        didSet {
            #if LOOM_PORTABLE
            stage.drag = nil
            #endif
        }
    }
    public var onDisplay: ((Screen) -> Void)?

    private var focus = ScreenFocus()
    private let stack: UInt64
    private var known: [UInt64: Screen]
    private var departing: UInt64 = 0

    public init(root: Screen) {
        screens = [root]
        displayed = root
        known = [Self.id(root): root]
        stage = LoomNavigationStage(frame: .zero)
        stack = UInt64(UInt(bitPattern: ObjectIdentifier(stage)))
        loom_stack_insert(stack, Self.id(root), 0)
    }

    deinit { loom_stack_free(stack) }

    private static func id(_ screen: Screen) -> UInt64 { UInt64(UInt(bitPattern: ObjectIdentifier(screen))) }

    @discardableResult
    package func change(_ screens: Screen..., with call: (_ stack: UInt64, _ id: (Screen) -> UInt64) -> LoomStackOutcome) -> (outcome: LoomStackOutcome, removed: [Screen]) {
        for screen in screens { known[Self.id(screen)] = screen }
        let outcome = call(stack, Self.id)
        return (outcome, read())
    }

    package func screen(_ id: UInt64) -> Screen? { known[id] }

    @discardableResult
    private func read() -> [Screen] {
        var ids = [UInt64](repeating: 0, count: screens.count + 4)
        var count = loom_stack_read(stack, &ids, ids.count)
        if count > ids.count {
            ids = [UInt64](repeating: 0, count: count)
            count = loom_stack_read(stack, &ids, ids.count)
        }
        guard count >= 2 else { return [] }
        let before = screens
        screens = ids[2..<count].compactMap { known[$0] }
        displayed = known[ids[0]] ?? displayed
        isLocked = ids[1] != 0
        let kept = Set(ids[2..<count])
        let removed = before.filter { !kept.contains(Self.id($0)) }
        for screen in removed { forgetFocus(for: screen) }
        known = known.filter { kept.contains($0.key) || $0.key == ids[0] }
        return removed
    }

    public func setRoot(_ screen: Screen) {
        if let root = screens.first, root !== screen { remove(root) }
        insert(screen, at: 0)
    }

    public func insert(_ screen: Screen, at index: Int) {
        known[Self.id(screen)] = screen
        loom_stack_insert(stack, Self.id(screen), index)
        read()
    }

    @discardableResult
    public func remove(_ screen: Screen) -> Bool {
        !change(screen) { loom_stack_remove($0, $1(screen), 0, false) }.removed.isEmpty
    }

    public func push(_ screen: Screen) { insert(screen, at: .max) }

    @discardableResult
    public func pop() -> Screen? { change { stack, _ in loom_stack_back(stack, 0, 0, false, false, false, false) }.removed.first }

    @discardableResult
    public func replace(with screen: Screen, above root: Screen) -> [Screen] {
        change(screen, root) {
            loom_stack_push($0, $1(screen), $1(root), LoomStackPush(animated: false, clears: true, shows_default: false, immediate: false,
                                                                   always: false, primary: false, main: false, requested: false, style: 0))
        }.removed
    }

    @discardableResult
    public func popToRoot() -> [Screen] { change { stack, _ in loom_stack_keep(stack, 1) }.removed }

    public func beginSwipe<View: LoomHost>(active: LoomPage<View>, previous: LoomPage<View>, distanceThreshold: Bool) {
        locked = true
        stage.swipeBackUsesDistanceThreshold = distanceThreshold
        interaction = (active.hosted, previous.hosted)
        swipe.begin(on: stage, active: active, previous: previous)
    }

    public func trackSwipe(_ delta: CGFloat, geometry: LoomStageGeometry) -> CGFloat {
        guard let pair = interaction else { return 0 }
        return swipe.update(on: stage, delta: delta, geometry: geometry, active: pair.active.view, activeMetrics: pair.active.metrics,
                            previous: pair.previous.view, previousMetrics: pair.previous.metrics)
    }

    public func cancelSwipe(geometry: LoomStageGeometry, duration: TimeInterval, curve: LoomStageCurve?, animated: Bool) {
        guard let pair = interaction else { return }
        interaction = nil
        locked = false
        let hidden = previous
        swipe.cancel(on: stage, geometry: geometry, active: pair.active.view, activeMetrics: pair.active.metrics,
                     previous: pair.previous.view, previousMetrics: pair.previous.metrics, duration: duration, curve: curve,
                     animated: animated, previousStillHidden: { [weak self, weak hidden] in self?.displayed !== hidden })
    }

    public var interactiveX: CGFloat? { interaction.map { stage.logicalX(of: $0.previous.view) } }

    package func departure(animated: Bool, keeps: Bool, previousKeeps: Bool) -> LoomStackDeparture {
        LoomStackDeparture(rawValue: loom_stack_finish(stack, departing, animated, keeps, previousKeeps).departure) ?? .stay
    }

    public func display<View: LoomHost>(_ screen: Screen, page: LoomPage<View>, replacing outgoing: LoomPage<View>?, push: Bool,
                                        geometry: LoomStageGeometry, duration: TimeInterval, interactiveX: CGFloat?,
                                        updateHeaders: () -> Void, departed: @escaping () -> Void, arrived: @escaping () -> Void,
                                        cleanup: @escaping () -> Void) {
        #if LOOM_PORTABLE
        if outgoing?.view.stageView?.isSliding == true { LoomHostMotion.advance(to: LoomHostMotion.now()) }
        #endif
        known[Self.id(screen)] = screen
        let section = LoomNavigationStage.sectionMotion
        let outgoingX = outgoing.map { stage.logicalX(of: $0.view) } ?? 0
        let plan = loom_stack_plan(stack, Self.id(screen), LoomStackChange(
            stage: geometry.input, incoming: page.metrics.route, outgoing: (outgoing?.metrics ?? page.metrics).route,
            base: duration, section: section?.duration ?? .nan, shift: section?.shift.map(Double.init) ?? .nan,
            from: outgoingX, finger: interactiveX.map(Double.init) ?? .nan, push: push, attached: page.view.isPlaced))
        let turn = plan.turn
        isLocked = true
        let commit = {
            self.known[Self.id(screen)] = screen
            self.displayed = screen
            self.onDisplay?(screen)
        }
        let leave = { [weak self] in
            self?.departing = turn
            departed()
        }
        let finish = { [weak self] in
            defer { cleanup() }
            guard let self, loom_stack_finish(self.stack, turn, false, false, false).current else { return }
            arrived()
            loom_stack_unlock(self.stack, turn)
            self.read()
        }
        defer { if interaction != nil { interaction = nil; swipe.removeUnderlays() } }
        guard let outgoing else {
            stage.attach(page.view)
            commit()
            leave()
            finish()
            updateHeaders()
            return
        }
        stage.transition(isPush: push, incoming: page, outgoing: outgoing, plan: plan, timing: section?.timing, commit: commit,
                         updateHeaders: updateHeaders, outgoingFinished: { [weak self] _ in if let self, loom_stack_finish(self.stack, turn, false, false, false).left { leave() } }, incomingFinished: { _ in finish() })
    }

    public func rememberFocus(for screen: Screen, in page: LoomHost, window: LoomHostWindow) {
        focus.remember(LoomFocusReturn(window.focusTarget, host: window.focusedHost), for: screen, page: page)
    }

    public func forgetFocus(for screen: Screen) { focus.forget(screen) }

    public func restoreFocus(for screen: Screen, in page: LoomHost, window: LoomHostWindow, over usual: LoomFocusTarget?) {
        guard let field = focus.take(for: screen, page: page, in: window) else { return }
        let chosen = window.focusTarget !== usual && LoomFocusReturn(window.focusTarget, host: window.focusedHost).isField(of: page)
        if !chosen { _ = window.focus(field) }
    }
}

extension LoomNavigationController {
    public func push(contentsOf pages: [Screen], display: (Screen) -> Void = { _ in }) {
        guard let last = pages.last else { return }
        for page in pages { push(page) }
        LoomStageTransaction.still { display(last) }
    }
}

package enum LoomStackDeparture: UInt8 {
    case release, detach, stay
}
