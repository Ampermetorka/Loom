import CLoomBridge
import Foundation

public enum ViewControllerStyle: UInt8 {
    case push, pop, none

    init(_ code: UInt8) { self = Self(rawValue: code) ?? .none }
}

struct NavigationTransition: Equatable {
    let style: ViewControllerStyle, abortsSwipe: Bool, removesPrevious: Bool

    var animated: Bool { style != .none }

    init(_ requested: ViewControllerStyle, attached: Bool, swiping: Bool, leavesStack: Bool, keepLeft: CGFloat) {
        let change = loom_nav_change(attached, requested != .none, requested == .push, swiping, leavesStack, keepLeft)
        (style, abortsSwipe, removesPrevious) = (change.animate ? requested : .none, change.abort, change.remove)
    }
}

enum NavigationTarget: Equatable {
    enum Action: String { case index, empty, close }

    case root, stay
    case screen(Int)

    init(_ action: Action, index: Int? = nil, depth: Int, locked: Bool, showsRoot: Bool) {
        let target = loom_nav_target(action == .close, action == .empty, index ?? 0, index != nil, depth, locked, showsRoot)
        self = target == -2 ? .root : target < 0 ? .stay : .screen(target)
    }
}
