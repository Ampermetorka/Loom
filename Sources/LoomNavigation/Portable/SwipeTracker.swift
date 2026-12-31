import CLoomBridge
import Foundation
import LoomCore

public struct LoomSwipeTracker: Equatable {
    public enum Direction: Equatable { case back, forward }
    public enum Phase: UInt8, Equatable { case began = 1, changed, committed, cancelled }

    struct Scroll { let phase: LoomEventPhase, deltaX: CGFloat, deltaY: CGFloat, time: TimeInterval }

    private var state: LoomSwipeUpdate
    public var direction: Direction { state.back ? .back : .forward }
    public var distance: CGFloat { state.distance }
    public var velocity: CGFloat { state.velocity }
    public var phase: Phase { Phase(rawValue: state.phase) ?? .cancelled }
    public var moved: Bool { state.moved }

    public static func == (a: Self, b: Self) -> Bool {
        (a.direction, a.phase) == (b.direction, b.phase) && (a.distance, a.velocity, a.state.time) == (b.distance, b.velocity, b.state.time)
    }

    private static func read(_ scroll: Scroll, inverted: Bool = true, rightToLeft: Bool = false) -> LoomSwipeUpdate {
        loom_nav_advance(.init(), UInt64(scroll.phase.rawValue), scroll.deltaX, scroll.deltaY, scroll.time, inverted, rightToLeft, 0, false)
    }

    public static func fingerDelta(scrollingDeltaX: CGFloat, inverted: Bool, rightToLeft: Bool) -> CGFloat {
        read(Scroll(phase: .began, deltaX: scrollingDeltaX, deltaY: 0, time: 0), inverted: inverted, rightToLeft: rightToLeft).finger
    }

    public static func isConsumed<Node: AnyObject>(at point: CGPoint, startingAt hit: Node?, parent: KeyPath<Node, Node?>) -> Bool {
        guard let hit else { return false }
        return sequence(first: hit, next: { $0[keyPath: parent] }).contains {
            ($0 as? LoomHorizontalScrollConsumer)?.consumesHorizontalScroll(atWindowPoint: point) == true
        }
    }

    public static func begins(scrollingDeltaX: CGFloat, scrollingDeltaY: CGFloat) -> Bool {
        read(Scroll(phase: .began, deltaX: scrollingDeltaX, deltaY: scrollingDeltaY, time: 0)).starts
    }

    public init(fingerDelta: CGFloat, at time: TimeInterval) {
        state = Self.read(Scroll(phase: .began, deltaX: fingerDelta, deltaY: 0, time: time))
    }

    init?(_ scroll: Scroll, inverted: Bool, rightToLeft: Bool) {
        state = Self.read(scroll, inverted: inverted, rightToLeft: rightToLeft)
        guard state.starts else { return nil }
    }

    func advanced(by scroll: Scroll?, inverted: Bool = true, rightToLeft: Bool = false, width: CGFloat = 0, flings: Bool = false) -> Self? {
        var result = self
        result.state = loom_nav_advance(state, UInt64(scroll?.phase.rawValue ?? .max), Double(scroll?.deltaX ?? 0), Double(scroll?.deltaY ?? 0), scroll?.time ?? 0, inverted, rightToLeft, width, flings)
        return result.state.phase == 0 ? nil : result
    }

    public mutating func track(fingerDelta: CGFloat, at time: TimeInterval) {
        self = advanced(by: Scroll(phase: .changed, deltaX: fingerDelta, deltaY: 0, time: time)) ?? self
    }

    package mutating func resume(_ position: CGFloat, velocity: CGFloat, time: TimeInterval) {
        (state.distance, state.velocity, state.time, state.phase, state.moved) = (position, velocity, time, Phase.changed.rawValue, true)
    }

    public mutating func settle(at available: CGFloat) {
        guard available.bitPattern != distance.bitPattern else { return }
        state.distance = loom_nav_settle(state, available)
    }

    public func ending(width: CGFloat, at time: TimeInterval, cancelled: Bool, flings: Bool) -> Self {
        advanced(by: Scroll(phase: cancelled ? .cancelled : .ended, deltaX: 0, deltaY: 0, time: time), width: width, flings: flings) ?? self
    }

    public var aborted: Self { advanced(by: nil) ?? self }
}
