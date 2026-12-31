import CLoomBridge
import Foundation

public enum LoomFieldCaret {
    public static func location(after text: String, replacing previous: String, caret: Range<Int>) -> Int {
        loom_field_location(Array(text.utf8), text.utf8.count, Array(previous.utf8), previous.utf8.count, caret.lowerBound, caret.upperBound)
    }
}
