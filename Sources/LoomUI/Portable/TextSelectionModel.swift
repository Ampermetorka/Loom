import Foundation

enum LoomTextSelectionRules {
    static let none = NSRange(location: NSNotFound, length: 0)

    static func holds(_ range: NSRange, length: Int) -> Bool {
        (0...length).contains(range.location) && (0...length - range.location).contains(range.length)
    }
}

public struct LoomHostedTextSelection {
    public let hasSelection: () -> Bool
    public let copy: () -> Void, clear: () -> Void

    public init(hasSelection: @escaping () -> Bool, copy: @escaping () -> Void, clear: @escaping () -> Void) {
        (self.hasSelection, self.copy, self.clear) = (hasSelection, copy, clear)
    }
}
