import CLoomBridge
import Foundation

public enum LoomShownTextSelection {
    private static func range(_ text: String, _ offset: Int, utf16: Bool, paragraph: Bool) -> Range<Int>? {
        let r = loom_shown_range(Array(text.utf8), text.utf8.count, offset, utf16, paragraph)
        return r.start < 0 ? nil : r.start..<r.end
    }

    private static func slice<V: Collection>(_ view: V, _ range: Range<Int>, in scalars: String.UnicodeScalarView) -> String? where V.Index == String.Index {
        guard range.lowerBound >= 0, range.upperBound <= view.count, let s = view.index(view.startIndex, offsetBy: range.lowerBound).samePosition(in: scalars), let e = view.index(view.startIndex, offsetBy: range.upperBound).samePosition(in: scalars) else { return nil }
        return String(scalars[s..<e])
    }

    public static func word(in string: NSString, atUTF16 offset: Int) -> NSRange? { range(string as String, offset, utf16: true, paragraph: false).map { NSRange($0) } }
    public static func word(in text: String, atUTF8 offset: Int) -> Range<Int> { range(text, offset, utf16: false, paragraph: false) ?? 0..<0 }
    public static func paragraph(in text: String, atUTF16 offset: Int) -> NSRange { NSRange(range(text, offset, utf16: true, paragraph: true) ?? 0..<0) }
    public static func paragraph(in text: String, atUTF8 offset: Int) -> Range<Int> { range(text, offset, utf16: false, paragraph: true) ?? 0..<0 }

    public static func copy(in string: NSString, utf16 range: NSRange) -> String? {
        guard (0...string.length).contains(range.location), (0...string.length - range.location).contains(range.length) else { return nil }
        let text = string as String
        return slice(text.utf16, range.location..<range.location + range.length, in: text.unicodeScalars)
    }

    public static func copy(in text: String, utf8 range: Range<Int>) -> String? { slice(text.utf8, range, in: text.unicodeScalars) }
}
