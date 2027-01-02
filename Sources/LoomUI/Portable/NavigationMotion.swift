import Foundation

public enum ViewControllerStyle: UInt8 {
    case push, pop, none

    init(_ code: UInt8) { self = Self(rawValue: code) ?? .none }
}

struct NavigationTransition: Equatable {
    let style: ViewControllerStyle, abortsSwipe: Bool, removesPrevious: Bool

    var animated: Bool { style != .none }

    init(_ requested: ViewControllerStyle, attached: Bool, swiping: Bool, leavesStack: Bool, keepLeft: CGFloat) {
        (style, abortsSwipe, removesPrevious) = (attached ? requested : .none, attached && (requested == .none || (requested == .push && swiping)), leavesStack || keepLeft > 0)
    }
}
