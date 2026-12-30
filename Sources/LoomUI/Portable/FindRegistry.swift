import CLoomBridge
import LoomCore
import Foundation

struct FindRegistry<Entry> {
    private(set) var generation = UUID(), entries: [Entry] = []
    mutating func add(_ glyphs: LoomFindGlyphGroup, of text: NSString, entry: (NSRange, LoomFindGlyphGroup) -> Entry) -> [LoomRenderedTextSegment] {
        var segments: [LoomRenderedTextSegment] = []
        glyphs.forEachSegment { range, glyphs in
            segments.append(LoomRenderedTextSegment(id: LoomRenderedTextID(generation: generation, index: entries.count), text: text.substring(with: range), sourceRange: range))
            entries.append(entry(range, glyphs))
        }
        return segments
    }
    mutating func invalidate() { generation = UUID(); entries.removeAll() }
}
struct FindTextFacts {
    var isLaidOut = true, isSecret = false, isEmpty = false, isDisplayed = true, isPlain = true
    func omission(clip: () -> CGRect?) -> (omitted: LoomRenderedTextSnapshot.Omission?, clip: CGRect?) {
        switch loom_find_omission(isLaidOut, isSecret, isEmpty, isDisplayed, isPlain) {
        case 0: return (nil, nil)
        case 1: return (.unrealizedContent, nil)
        case 3: if let frame = clip() { return (nil, frame) }
        default: break
        }
        return (.unsupportedContent, nil)
    }
}
