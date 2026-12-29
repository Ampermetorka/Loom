import CLoomBridge
import Foundation

package enum TextMorphDiff {
    struct Grapheme {
        let location: Int
        let text: String
        let kind: Kind
    }

    package enum Kind {
        case word, space, mark
    }

    package struct Window {
        package let a: NSRange
        package let b: NSRange
    }

    static func graphemes(_ s: NSString) -> [Grapheme] {
        graphemes(s, in: NSRange(location: 0, length: s.length))
    }

    static func graphemes(_ s: NSString, in range: NSRange) -> [Grapheme] {
        guard range.length > 0 else { return [] }
        var out: [Grapheme] = []
        out.reserveCapacity(range.length)
        clusters(s, in: range) { text, r in
            out.append(Grapheme(location: r.location, text: text, kind: kind(text)))
        }
        return out
    }

    package static func isPlain(_ u: unichar) -> Bool {
        switch u {
        case 0x00...0x7E, 0xA0...0xAC, 0xAE...0x2FF, 0x370...0x3FF, 0x400...0x482, 0x48A...0x52F,
             0x2010...0x2027, 0x2030...0x205E, 0x20A0...0x20BF, 0x2116: return true
        default: return false
        }
    }

    private static func isHint(_ u: unichar) -> Bool { u >= 0xF860 && u <= 0xF86B }

    package static func clusters(_ s: NSString, in range: NSRange, _ body: (String, NSRange) -> Void) {
        let n = range.length
        guard n > 0 else { return }
        var units = [unichar](repeating: 0, count: n)
        s.getCharacters(&units, range: range)
        let lead = min(4, range.location)
        var before = [unichar](repeating: 0, count: lead)
        s.getCharacters(&before, range: NSRange(location: range.location - lead, length: lead))
        let open = before.last.map(isPlain) ?? true
        let close = NSMaxRange(range) == s.length || isPlain(s.character(at: NSMaxRange(range)))
        let hasHints = before.contains(where: isHint) || units.contains(where: isHint)
        func hinted(_ k: Int) -> Bool {
            guard hasHints else { return false }
            for back in 1...4 {
                let index = k - back
                guard index >= -lead else { break }
                if isHint(index >= 0 ? units[index] : before[lead + index]) { return true }
            }
            return false
        }
        func boundary(_ k: Int) -> Bool {
            guard k == 0 ? open && isPlain(units[0]) : k == n ? close && isPlain(units[n - 1]) : isPlain(units[k - 1]) && isPlain(units[k]) else { return false }
            return !hinted(k)
        }
        var i = 0
        var starts = boundary(0)
        while i < n {
            let ends = boundary(i + 1)
            if starts, ends, let scalar = Unicode.Scalar(units[i]) {
                body(String(Character(scalar)), NSRange(location: range.location + i, length: 1))
                i += 1
                continue
            }
            #if canImport(Darwin)
            var j = i + 1
            while j < n, !boundary(j) { j += 1 }
            withoutActuallyEscaping(body) { other in
                s.enumerateSubstrings(in: NSRange(location: range.location + i, length: j - i), options: .byComposedCharacterSequences) { sub, r, _, _ in
                    other(sub ?? "", r)
                }
            }
            i = j
            #else
            let j = min(n, max(i + 1, NSMaxRange(s.rangeOfComposedCharacterSequence(at: range.location + i)) - range.location))
            let r = NSRange(location: range.location + i, length: j - i)
            body(s.substring(with: r), r)
            i = j
            #endif
            starts = boundary(i)
        }
    }

    private static let kinds: [Kind] = (0 ..< 0x530).map { Unicode.Scalar(UInt16($0)).map(scannedKind) ?? .mark }

    package static func kind(_ g: String) -> Kind {
        g.unicodeScalars.first.map(kind) ?? .space
    }

    static func kind(_ u: Unicode.Scalar) -> Kind {
        u.value < 0x530 ? kinds[Int(u.value)] : scannedKind(u)
    }

    private static func scannedKind(_ u: Unicode.Scalar) -> Kind {
        if CharacterSet.whitespacesAndNewlines.contains(u) { return .space }
        if CharacterSet.alphanumerics.contains(u) { return .word }
        return .mark
    }

    private static func units(_ text: NSString, in range: NSRange) -> [UInt16] {
        var units = [UInt16](repeating: 0, count: range.length)
        text.getCharacters(&units, range: range)
        return units
    }

    private static func input(_ text: NSString, for range: NSRange) -> (units: [UInt16], start: Int) {
        if range.length < text.length / 2 {
            let start = max(0, range.location - 4)
            let end = min(text.length, NSMaxRange(range) + 1)
            let part = units(text, in: NSRange(start..<end))
            if part.allSatisfy(isPlain) { return (part, range.location - start) }
        }
        return (units(text, in: NSRange(0..<text.length)), range.location)
    }

    package static func window(_ a: NSString, _ b: NSString, expandToSpace: Bool = false) -> Window {
        let old = units(a, in: NSRange(0..<a.length)), new = units(b, in: NSRange(0..<b.length))
        let w = loom_text_window(old, old.count, new, new.count, expandToSpace)
        return Window(a: NSRange(w.old_start..<w.old_end), b: NSRange(w.new_start..<w.new_end))
    }

    package static func pairs(in a: NSString, _ b: NSString, rangeA: NSRange, rangeB: NSRange, into result: inout [Int: Int]) {
        addPairs(a, b, rangeA, rangeB, whole: false, into: &result)
    }

    package static func pairs(_ a: NSString, _ b: NSString) -> [Int: Int] {
        var result: [Int: Int] = [:]
        result.reserveCapacity(min(a.length, b.length))
        addPairs(a, b, NSRange(0..<a.length), NSRange(0..<b.length), whole: true, into: &result)
        return result
    }

    private static func addPairs(_ a: NSString, _ b: NSString, _ ra: NSRange, _ rb: NSRange, whole: Bool, into result: inout [Int: Int]) {
        guard ra.length > 0, rb.length > 0 else { return }
        let old = input(a, for: ra), new = input(b, for: rb)
        let part = LoomTextWindow(old_start: old.start, old_end: old.start + ra.length,
                                  new_start: new.start, new_end: new.start + rb.length)
        var matches = [UInt32](repeating: 0, count: ra.length)
        guard loom_text_pairs(old.units, old.units.count, new.units, new.units.count, part, whole, &matches, matches.count) == LOOM_BRIDGE_DONE else { return }
        let offset = rb.location - new.start
        for i in matches.indices where matches[i] != 0 {
            result[ra.location + i] = offset + Int(matches[i]) - 1
        }
    }
}
