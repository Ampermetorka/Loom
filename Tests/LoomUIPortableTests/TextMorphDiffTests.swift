import Foundation
import XCTest
@testable import LoomCore

final class TextMorphDiffTests: XCTestCase {
    private struct Random {
        var state: UInt64
        mutating func below(_ n: Int) -> Int {
            state ^= state << 13
            state ^= state >> 7
            state ^= state << 17
            return Int(state % UInt64(n))
        }
    }

    private let plain: [unichar] = (0...0x2200).map { unichar($0) }.filter(TextMorphDiff.isPlain)

    private func whole(_ s: NSString) -> [NSRange] {
        var out: [NSRange] = []
        s.enumerateSubstrings(in: NSRange(location: 0, length: s.length), options: .byComposedCharacterSequences) { _, r, _, _ in out.append(r) }
        return out
    }

    private func graphemes(_ s: NSString, in range: NSRange) -> [(text: String, location: Int)] {
        var out: [(String, Int)] = []
        TextMorphDiff.clusters(s, in: range) { text, r in out.append((text, r.location)) }
        return out
    }

    func testGraphemesOfARangeStayInsideTheRange() {
        let s = "ab 👍🏽 cd 🇷🇺 ef" as NSString
        XCTAssertEqual(graphemes(s, in: NSRange(location: 3, length: 4)).map(\.location), [3])
        XCTAssertEqual(graphemes(s, in: NSRange(location: 8, length: 7)).map(\.location), [8, 9, 10, 11])
        XCTAssertEqual(graphemes(s, in: NSRange(location: 0, length: 2)).map(\.text), ["a", "b"])
    }

    func testATranscodingHintKeepsTheUnitsThatFoundationJoinsToIt() {
        for text in ["ab\u{F860}ABcd", "\u{F862}ABCDE", "a\u{F861}ABC"] {
            let s = text as NSString
            XCTAssertEqual(graphemes(s, in: NSRange(location: 0, length: s.length)).map(\.location), whole(s).map(\.location), text)
        }
    }

    func testARangeGetsNoLetterFromOutside() {
        let s = "\u{10400}\u{034F}B c" as NSString
        var found: [NSRange] = []
        TextMorphDiff.clusters(s, in: NSRange(location: 3, length: 3)) { _, r in found.append(r) }
        XCTAssertEqual(found, [NSRange(location: 3, length: 1), NSRange(location: 4, length: 1), NSRange(location: 5, length: 1)])
    }

    func testARangeCutsALetterThatReachesOutside() {
        func found(_ text: String, _ location: Int, _ length: Int) -> [NSRange] {
            var out: [NSRange] = []
            TextMorphDiff.clusters(text as NSString, in: NSRange(location: location, length: length)) { _, r in out.append(r) }
            return out
        }
        let one = { NSRange(location: $0, length: 1) }
        XCTAssertEqual(found("e\u{301}x", 1, 2), [one(1), one(2)])
        XCTAssertEqual(found("ae\u{301}", 0, 2), [one(0), one(1)])
        XCTAssertEqual(found("👍a", 1, 2), [one(1), one(2)])
        XCTAssertEqual(found("a👍", 0, 2), [one(0), one(1)])
        XCTAssertEqual(found("a\r\nb", 0, 4), [one(0), one(1), one(2), one(3)])
        XCTAssertEqual(found("a\r\nb", 2, 2), [one(2), one(3)])
    }

    func testPlainUnitsAreSingleClustersBesideEachOther() {
        for (index, unit) in plain.enumerated() {
            var row = [unichar](repeating: unit, count: 320)
            for k in 0..<160 { row[k * 2 + 1] = plain[(k * 8 + index) % plain.count] }
            let found = whole(NSString(characters: row, length: row.count))
            XCTAssertEqual(found.count, row.count, "unit \(String(unit, radix: 16))")
            XCTAssertTrue(found.allSatisfy { $0.length == 1 }, "unit \(String(unit, radix: 16))")
        }
    }

    func testClustersOfARangeAreTheClustersOfTheWholeText() {
        let hard: [[unichar]] = [
            [0x301], [0x200D], [0xFE0F], [0xD83D, 0xDC68, 0x200D, 0xD83D, 0xDC69, 0x200D, 0xD83D, 0xDC67], [0xD83C, 0xDDF7, 0xD83C, 0xDDFA], [0xD83C, 0xDDFA],
            [0xD83D, 0xDC4D, 0xD83C, 0xDFFD], [0xD83C, 0xDFFD], [0xD55C], [0x1100, 0x1161], [0x11A8], [0x600], [0x903], [0x915, 0x94D, 0x937], [0xE33], [0xE01, 0xE31],
            [0x200B], [0xAD], [0x7F], [0x85], [0x2028], [0x23, 0xFE0F, 0x20E3], [0x308], [0x0D, 0x0A], [0x0A], [0xA9], [0x203C], [0x4E2D], [0x3099], [0xD83D], [0xDC4D], [0xF860], [0xF861], [0xF862], [0xF86B], [0xF86C], [0xD801, 0xDC00], [0x34F],
        ]
        var random = Random(state: 5), checked = 0
        for round in 0..<4000 {
            var units: [unichar] = []
            for _ in 0..<(1 + random.below(14)) {
                if random.below(round % 3 == 0 ? 2 : 5) == 0 { units += hard[random.below(hard.count)] } else { units.append(plain[random.below(random.below(3) == 0 ? plain.count : 127)]) }
            }
            let s = NSString(characters: units, length: units.count)
            let all = whole(s)
            #if canImport(Darwin)
            let cuts = Array(0...s.length)
            #else
            guard zip(all, all.dropFirst()).allSatisfy({ NSMaxRange($0) == $1.location }) else { continue }
            let cuts = all.map(\.location) + [s.length]
            #endif
            for _ in 0..<5 {
                let lo = random.below(cuts.count), hi = lo + random.below(cuts.count - lo)
                let range = NSRange(location: cuts[lo], length: cuts[hi] - cuts[lo])
                var found: [NSRange] = [], texts: [String] = []
                TextMorphDiff.clusters(s, in: range) { text, r in
                    found.append(r)
                    texts.append(text)
                }
                #if canImport(Darwin)
                var expected: [NSRange] = [], expectedTexts: [String] = []
                s.enumerateSubstrings(in: range, options: .byComposedCharacterSequences) { text, r, _, _ in
                    expected.append(r)
                    expectedTexts.append(text ?? "")
                }
                #else
                let expected = all.filter { $0.location >= range.location && NSMaxRange($0) <= NSMaxRange(range) }
                let expectedTexts = expected.map { s.substring(with: $0) }
                #endif
                XCTAssertEqual(found, expected, "\(units.map { String($0, radix: 16) }) \(range)")
                XCTAssertEqual(texts, expectedTexts)
                checked += 1
            }
        }
        XCTAssertGreaterThan(checked, 15000)
    }
}
