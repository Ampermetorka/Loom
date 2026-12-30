#if canImport(AppKit) && canImport(CoreText)
import CoreText
#endif
import LoomCore
#if canImport(AppKit) && !LOOM_PORTABLE
import AppKit
#endif
import XCTest
@testable import LoomUI

final class TextEditorTypesetterEditTests: XCTestCase {
    private typealias Sample = TextEditorSample

    func testEveryChangeIsReportedAfterTheText() {
        let laid = TextEditorLines(width: 200)
        var edits: [String] = []
        laid.onEdit = { [unowned laid] range, delta, characters, attributes in
            edits.append("\(range.location)+\(range.length) \(delta) \(characters) \(attributes) \(laid.text.length)")
        }
        laid.setText(Sample.plain("abc"))
        laid.replace(NSRange(location: 1, length: 2), with: Sample.plain("שלום\n"))
        laid.replace(NSRange(location: 0, length: 1), with: NSAttributedString(string: ""))
        XCTAssertEqual(edits, ["0+3 3 true true 3", "1+5 3 true true 6", "0+0 -1 true true 5"])
        edits = []
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: false)
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: false)
        XCTAssertEqual(edits, ["0+5 0 false true 5"])
        XCTAssertEqual(laid.rows.first?.used.maxX ?? 0, 200, accuracy: 0.01)
        laid.setText(Sample.plain("abc\n"))
        laid.alignParagraphs(around: NSRange(location: 0, length: 0), interfaceRightToLeft: true)
        edits = []
        laid.alignParagraphs(around: NSRange(location: 4, length: 0), interfaceRightToLeft: false)
        XCTAssertEqual(edits, [])
    }

    func testNumbersWithoutAnEndKeepTheText() {
        let laid = TextEditorLines(Sample.plain("one two"), width: .infinity)
        XCTAssertEqual(laid.rows.map(\.row), [NSRange(location: 0, length: 7)])
        let loose = NSMutableAttributedString(attributedString: Sample.plain("three "))
        for value in [Double.nan, .infinity, -.infinity] {
            loose.addAttribute(.kern, value: value, range: NSRange(location: 0, length: 6))
            laid.replace(NSRange(location: 0, length: 0), with: loose)
            _ = laid.used
            laid.replace(NSRange(location: 0, length: 6), with: Sample.plain("four "))
            let fresh = TextEditorLines(NSAttributedString(attributedString: laid.text), width: TextEditorLines.unlimited)
            XCTAssertEqual(laid.used, fresh.used)
            XCTAssertEqual(laid.caret(at: laid.text.length), fresh.caret(at: fresh.text.length))
        }
    }

    func testFlagsMoveWithTheText() {
        for (range, text, expected) in [(5..<5, "XY", "..###..###...."), (2..<2, "XY", "....######...."), (8..<8, "XY", "..######......"), (4..<6, "XYZ", "..##...##...."),
                                        (4..<6, "", "..####...."), (0..<4, "Q", ".####...."), (1..<9, "XYZ", ".......")] {
            let laid = TextEditorLines(Sample.plain("abcdefghijkl"), width: 200)
            laid.flag(NSRange(location: 2, length: 6), .spelling)
            laid.replace(NSRange(location: range.lowerBound, length: range.count), with: Sample.plain(text))
            XCTAssertEqual((0..<laid.text.length).map { laid.flagState(at: $0) == nil ? "." : "#" }.joined(), expected)
        }
    }

    func testFlagsJoinSplitAndClear() {
        let laid = TextEditorLines(Sample.plain("abcdefgh"), width: 200)
        laid.flag(NSRange(location: 0, length: 2), .spelling)
        laid.flag(NSRange(location: 4, length: 2), .grammar)
        laid.flag(NSRange(location: 2, length: 2), .spelling)
        XCTAssertEqual(laid.flags().map(\.range), [NSRange(location: 0, length: 4), NSRange(location: 4, length: 2)])
        XCTAssertEqual(laid.flagState(at: 5)?.state, LoomTextCheckingSession.Mark.grammar.rawValue)
        laid.clearFlags(in: NSRange(location: 1, length: 4))
        XCTAssertEqual(laid.flags().map(\.range), [NSRange(location: 0, length: 1), NSRange(location: 5, length: 1)])
    }

    func testRandomFlagsEqualAValueForEachCharacter() {
        var random = Sample.Random(state: 104_729)
        for round in 0..<60 {
            var flags = TextEditorMarks<Int>(), values = Array(repeating: 0, count: 60)
            for step in 0..<40 {
                let start = Int.random(in: 0...values.count, using: &random), end = min(values.count, start + Int.random(in: 0...12, using: &random))
                let range = NSRange(location: start, length: end - start), value = Int.random(in: 0...3, using: &random)
                switch value {
                case 0: flags.clear(range)
                case 3: flags.edit(range, length: 6)
                default: flags.set(value, in: range)
                }
                values.replaceSubrange(start..<end, with: Array(repeating: value % 3, count: value == 3 ? 6 : range.length))
                XCTAssertEqual(values.indices.map { flags.run(at: $0)?.value ?? 0 }, values, "round \(round) step \(step)")
                XCTAssertEqual(flags.runs.count, values.indices.filter { values[$0] != 0 && ($0 == 0 || values[$0 - 1] != values[$0]) }.count, "round \(round) step \(step)")
            }
        }
    }

    func testMarkedTextIsUnderlinedInTheVisibleLines() throws {
        let laid = TextEditorLines(Sample.plain("abc\ndef\nghi"), width: 200), rows = laid.rows
        laid.underline(NSRange(location: 1, length: 4), .marked)
        laid.underline(NSRange(location: 5, length: 1), .clause)
        let drawn = try XCTUnwrap(laid.drawing(in: rows[1].line.insetBy(dx: 0, dy: 1), scale: 2)), second = laid.caret(at: 5).minX
        XCTAssertEqual(drawn.lines.count, 1)
        XCTAssertEqual(drawn.origins, [CGPoint(x: 0, y: rows[1].baseline)])
        XCTAssertEqual(drawn.fills.map(\.rect.minX), [0, second])
        XCTAssertGreaterThan(drawn.fills[1].rect.height, drawn.fills[0].rect.height)
        XCTAssertEqual(laid.drawing(in: CGRect(origin: .zero, size: laid.used.size), scale: 2)?.fills.count, 3)
        laid.clearUnderlines()
        XCTAssertEqual(laid.drawing(in: rows[1].line, scale: 2)?.fills.count, 0)
        XCTAssertNil(laid.drawing(in: CGRect(x: 0, y: 900, width: 10, height: 10), scale: 2))
    }

    func testChangesBetweenTwoQuestionsReachRustAsOne() {
        for seed in 0..<12 {
            var random = Sample.Random(state: UInt64(seed + 1) &* 7919)
            let laid = TextEditorLines(Sample.random(&random, words: 30), width: [40, 120, 300][seed % 3])
            for step in 0..<12 {
                _ = laid.used
                for _ in 0...step % 4 {
                    let start = Int.random(in: 0...laid.text.length, using: &random), length = Int.random(in: 0...min(9, laid.text.length - start), using: &random)
                    laid.replace(NSRange(location: start, length: length), with: Sample.random(&random, words: step % 3))
                    if step % 5 == 0, laid.text.length > 4 { laid.storage.addAttribute(.font, value: LoomFont.boldSystemFont(ofSize: 21), range: NSRange(location: 1, length: 3)) }
                }
                let fresh = TextEditorLines(NSAttributedString(attributedString: laid.text), width: laid.width), note = "seed \(seed) step \(step)"
                XCTAssertEqual(laid.rows.map(\.row), fresh.rows.map(\.row), note)
                XCTAssertEqual(laid.rows.map(\.line), fresh.rows.map(\.line), note)
                XCTAssertEqual(laid.rows.map(\.bounds), fresh.rows.map(\.bounds), note)
                XCTAssertEqual(laid.used, fresh.used, note)
            }
        }
    }

    func testADrawingKeepsTheColorsOfTheText() throws {
        let red = LoomColor(red: 1, green: 0, blue: 0, alpha: 1), blue = LoomColor(red: 0, green: 0, blue: 1, alpha: 1)
        let laid = TextEditorLines(Sample.plain("abcd"), width: 200)
        #if canImport(AppKit) && !LOOM_PORTABLE
        let foreground = try XCTUnwrap(NSColor(cgColor: red))
        #else
        let foreground = red
        #endif
        laid.storage.addAttribute(.foregroundColor, value: foreground, range: NSRange(location: 0, length: 3))
        laid.setInk(blue, in: NSRange(location: 1, length: 1))
        let colors = Self.colors(try XCTUnwrap(laid.drawing(in: laid.used, scale: 1)?.lines.first))
        XCTAssertEqual(colors.prefix(3), [red, blue, red])
        XCTAssertNotEqual(colors[3], red)
        laid.setInk(nil, in: NSRange(location: 0, length: 4))
        XCTAssertEqual(Self.colors(try XCTUnwrap(laid.drawing(in: laid.used, scale: 1)?.lines.first))[1], red)
    }

    private static func colors(_ line: LoomShapedLine) -> [LoomColor?] {
        #if canImport(AppKit) && canImport(CoreText)
        return (CTLineGetGlyphRuns(line) as? [CTRun] ?? []).flatMap { run -> [LoomColor?] in
            let fields = CTRunGetAttributes(run) as? [String: Any] ?? [:]
            return Array(repeating: LoomColor.attribute(fields[LoomCoreTextBackend.colorKey.rawValue]), count: CTRunGetGlyphCount(run))
        }
        #else
        return line.glyphs.map(\.style.color)
        #endif
    }
}
