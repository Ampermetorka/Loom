import CLoomBridge
import Foundation

public struct LoomStepSliderState {
    public struct Release: Equatable {
        public let from: CGFloat
        public let index: Int
        public let changes: Bool
    }

    private var state = LoomStepState()

    public init() {}

    public var current: Int { state.current }
    public var tracking: Bool { state.pressed }
    public var lifted: Bool { state.lifted }
    public var target: CGFloat { state.position }

    public func lensPose(in geometry: LoomStepSliderGeometry, from previous: CGRect?) -> LoomThumbLensPose {
        let pose = loom_step_pose(state, geometry.track, LoomControlRect(previous ?? .zero), previous != nil)
        return LoomThumbLensPose(start: LoomStepSliderGeometry.rect(pose.start), frame: LoomStepSliderGeometry.rect(pose.frame), isLifted: pose.lifted)
    }

    public func position(at time: TimeInterval) -> CGFloat { loom_step_place(state, time) }

    private mutating func apply(_ change: LoomStepChange) -> LoomStepChange {
        state = change.state
        return change
    }

    public mutating func show(_ value: Double, count: Int, changed: Bool, at time: TimeInterval) -> Bool {
        apply(loom_step_show(state, value, count, changed, time)).accepted
    }

    public mutating func press(at point: CGPoint, in geometry: LoomStepSliderGeometry, lifts: Bool, reduceMotion: Bool, time: TimeInterval) -> CGFloat? {
        let change = apply(loom_step_press(state, geometry.track, LoomVectorPoint(x: point.x, y: point.y), lifts, reduceMotion, time))
        return change.accepted ? change.from : nil
    }

    public mutating func drag(toX x: CGFloat, in geometry: LoomStepSliderGeometry) -> Bool {
        apply(loom_step_drag(state, geometry.track, x)).accepted
    }

    public mutating func release(reduceMotion: Bool, time: TimeInterval) -> Release? {
        let change = apply(loom_step_release(state, reduceMotion, time))
        return change.accepted ? Release(from: change.from, index: change.index, changes: change.changes) : nil
    }

    public mutating func step(_ delta: Int) -> Int? {
        let change = apply(loom_step_nudge(state, delta))
        return change.accepted ? change.index : nil
    }
}
