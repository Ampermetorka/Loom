import Foundation

public enum ScrollDirection { case top, bottom, none }

public struct ScrollPosition: Equatable {
    public let rect: CGRect, visibleRows: NSRange, direction: ScrollDirection

    public init(_ rect: CGRect = .zero, _ direction: ScrollDirection = .none, _ visibleRows: NSRange = NSRange(location: NSNotFound, length: 0)) {
        (self.rect, self.visibleRows, self.direction) = (rect, visibleRows, direction)
    }
}

public class TableScrollListener: NSObject {
    public let handler: (ScrollPosition) -> Void
    public let dispatchWhenVisibleRangeUpdated: Bool

    public init(dispatchWhenVisibleRangeUpdated: Bool = true, _ handler: @escaping (ScrollPosition) -> Void) {
        self.dispatchWhenVisibleRangeUpdated = dispatchWhenVisibleRangeUpdated
        self.handler = handler
    }
}
