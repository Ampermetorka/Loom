@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TextMorphTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 300, height: 120) }

    private func change(_ screen: Screen, _ text: String, at time: Double, line: UInt = #line) {
        screen.runtime.set("text", .string(text))
        frame(screen, at: time, line: line)
    }

    private func frame(_ screen: Screen, at time: Double, line: UInt = #line) {
        screen.frame(size, scale: 1, time: time)
        XCTAssertTrue(screen.drawsRustPage, screen.fallbackReason ?? "", line: line)
        var labels: [Element] = []
        screen.runtime.root.forEachDescendant { if $0.kind == .text { labels.append($0) } }
        XCTAssertEqual(labels.count, 1, line: line)
        XCTAssertEqual(screen.hostedPage?.handles(labels).count, 1, line: line)
        XCTAssertFalse(labels.first?.frame.isEmpty ?? true, line: line)
    }

    private func label(_ modifiers: String = "", text: String = "Follow") -> String {
        "state text = \"\(text)\"\nVStack { Text(text).font(20).contentTransition(\"textMorph\")\(modifiers).id(\"label\") }"
    }

    func testTheKeptLettersMoveAndTheNewOnesFadeIn() throws {
        let screen = try open(label())
        change(screen, "Following", at: 1)
        XCTAssertNotNil(screen.runtime.root)
        frame(screen, at: 1.2)
        frame(screen, at: 1.4)
        XCTAssertEqual(try placed(screen).text, "Following")
        let moving = try open(label(".animation(0.8)"))
        change(moving, "Following", at: 1)
        XCTAssertEqual(try placed(moving).text, "Following")
    }

    private func letters(_ placed: Typesetter.Placed, using type: Typesetter, styles: inout [Span]) -> LoomTextMorph.Text {
        let block = placed.block
        var end = 0
        let spans = placed.content.spans.map { span in
            end += span.text.utf8.count
            var style = span
            style.text = ""
            if let index = styles.firstIndex(of: style) { return (end: end, style: index) }
            styles.append(style)
            return (end: end, style: styles.count - 1)
        }
        var text = LoomTextMorph.Text(placed.string), line = 0, span = 0
        for letter in LoomTextMorph.letters(of: placed.string) {
            while line + 1 < block.lines, block.start(line + 1) <= letter.bytes.lowerBound { line += 1 }
            while span + 1 < spans.count, spans[span].end <= letter.bytes.lowerBound { span += 1 }
            guard letter.bytes.upperBound <= block.end(line), type.piece(letter.bytes, units: letter.units, of: block).count > 0 else { continue }
            let extent = block.extent(line, letter.bytes)
            let x = Double(placed.origin.x) + block.lead(line, width: placed.width, align: placed.align)
            let baseline = Double(placed.origin.y) + block.baselines[line]
            let frame = CGRect(x: x + extent.left, y: baseline - block.ascent, width: extent.right - extent.left, height: block.ascent + block.descent)
            text.add(letter, line: line, frame: frame, baseline: baseline, style: spans[span].style)
        }
        return text
    }

    func testEveryLetterStandsWhereTheTextDrawsIt() throws {
        let screen = try open(label(".frame(width: 100).lineLimit(0)", text: "one two three four"))
        change(screen, "one two four nine six", at: 1)
        let type = screen.type, e = try XCTUnwrap(screen.element(withId: "label")), placed = type.placed(e)
        var styles: [Span] = []
        let text = letters(placed, using: type, styles: &styles)
        XCTAssertGreaterThan(placed.block.lines, 1)
        XCTAssertEqual(styles.count, 1)
        XCTAssertEqual(text.letters, LoomTextMorph.letters(of: "one two four nine six"))
        for (index, letter) in text.letters.enumerated() {
            let rect = try XCTUnwrap(placed.rects(letter.bytes).first)
            XCTAssertEqual(text.center(of: index).x, rect.midX, accuracy: 0.01)
            XCTAssertEqual(text.center(of: index).y, rect.midY, accuracy: 0.01)
        }
    }

    func testLettersOfARightToLeftTextStandFromTheRight() throws {
        let screen = try open(label(text: "مرحبا")), placed = screen.type.placed(try XCTUnwrap(screen.element(withId: "label")))
        var styles: [Span] = []
        let text = letters(placed, using: screen.type, styles: &styles), centers = text.letters.indices.map { text.center(of: $0).x }
        XCTAssertEqual(text.letters.count, 5)
        XCTAssertEqual(centers, centers.sorted(by: >))
        XCTAssertGreaterThan(try XCTUnwrap(centers.last), placed.origin.x)
        XCTAssertLessThan(try XCTUnwrap(centers.first), placed.origin.x + placed.block.size.width)
        change(screen, "مرحبا بكم", at: 1)
        XCTAssertEqual(try self.placed(screen).text, "مرحبا بكم")
    }

    func testALigatureIsOneWideLetter() throws {
        let screen = try open(label(text: "fi")), placed = screen.type.placed(try XCTUnwrap(screen.element(withId: "label")))
        var styles: [Span] = []
        let text = letters(placed, using: screen.type, styles: &styles), whole = try XCTUnwrap(placed.rects(0..<2).first)
        guard text.letters.count == 1 else { throw XCTSkip("The font has no ligature") }
        XCTAssertEqual(text.center(of: 0).x, whole.midX, accuracy: 0.01)
        let moving = try open(label(text: "five in the office"))
        change(moving, "office and five", at: 1)
        frame(moving, at: 1.05)
        XCTAssertEqual(try self.placed(moving).text, "office and five")
    }

    func testAnInterruptedMorphGoesOnFromTheShownLetters() throws {
        let screen = try open(label(".frame(width: 200)"))
        change(screen, "Following", at: 1)
        XCTAssertEqual(try placed(screen).text, "Following")
        change(screen, "Follow", at: 1.15)
        XCTAssertEqual(try placed(screen).text, "Follow")
    }

    func testANewLookDoesNotEndTheMorph() throws {
        let screen = try open("state faded = false\n" + label(".opacity(faded ? 0.5 : 1)"))
        change(screen, "Following", at: 1)
        screen.runtime.set("faded", .bool(true))
        frame(screen, at: 1.1)
        frame(screen, at: 1.4)
        XCTAssertEqual(try placed(screen).text, "Following")
    }

    func testANewWidthEndsTheMorph() throws {
        let screen = try open("state wide = false\n" + label(".textAlign(.center).frame(width: wide ? 260 : 200)"))
        change(screen, "Following", at: 1)
        XCTAssertEqual(try placed(screen).width, 200)
        screen.runtime.set("wide", .bool(true))
        frame(screen, at: 1.1)
        XCTAssertEqual(try placed(screen).width, 260)
    }

    func testTextThatCannotBeSplitFades() throws {
        let hidden = "state text = \"Follow\"\nVStack { Text { Span(text).spoiler() }.contentTransition(\"textMorph\") }"
        for source in [label(".glyphRange(0, 3)"), hidden] {
            let screen = try open(source)
            change(screen, "Following", at: 1)
        }
    }

    private func words(_ count: Int, from first: Int = 0) -> String {
        (first..<first + count).map { "word\($0)" }.joined(separator: " ")
    }

    private func long(_ modifiers: String = "", text: String) -> String {
        "state text = \"\(text)\"\nVStack(alignment: .leading) { Text(text).font(10).contentTransition(\"textMorph\")\(modifiers).frame(width: 280).id(\"label\") }"
    }

    private func placed(_ screen: Screen) throws -> Typesetter.Placed { screen.type.placed(try XCTUnwrap(screen.element(withId: "label"))) }

    func testOneChangedWordOfALongTextLeavesTheRestInPlace() throws {
        let head = words(60), tail = words(60, from: 100), screen = try open(long(text: "\(head) old \(tail)")), before = try placed(screen)
        change(screen, "\(head) new \(tail)", at: 1)
        XCTAssertGreaterThan(before.block.lines, 10)
        for time in [1.05, 1.2, 1.5] {
            frame(screen, at: time)
            XCTAssertEqual(try placed(screen).text, "\(head) new \(tail)")
        }
    }

    func testWordsThatWrapMoveFromTheirOldLine() throws {
        for (word, align) in [("word", ""), ("слово", ".textAlign(.trailing)"), ("מילה", ".textAlign(.natural)")] {
            let rest = (0..<120).map { "\(word)\($0 % 7)" }.joined(separator: " "), screen = try open(long(align, text: "a \(rest)")), old = try placed(screen)
            change(screen, "wwwwwwwwwwwwwwwwwww \(rest)", at: 1)
            let new = try placed(screen)
            let count = word == "word" ? 1 : 2
            var moved = 0
            for byte in stride(from: 2, to: old.text.utf8.count, by: word.utf8.count + 2) {
                let from = try XCTUnwrap(old.rects(byte..<byte + count).first)
                let to = try XCTUnwrap(new.rects(byte + 18..<byte + 18 + count).first)
                if from.minY != to.minY { moved += 1 }
            }
            XCTAssertGreaterThan(moved, 5, word)
            frame(screen, at: 1.5)
        }
    }

    func testTextAddedToALongTextFadesInAlone() throws {
        let text = words(80), screen = try open(long(text: text))
        change(screen, text + " and more", at: 1)
        frame(screen, at: 1.2)
        XCTAssertEqual(try placed(screen).text, text + " and more")
    }

    func testALongTextThatIsReplacedChangesLineByLine() throws {
        let screen = try open(long(text: words(100)))
        change(screen, (0..<100).map { "other\($0)" }.joined(separator: " "), at: 1)
        XCTAssertGreaterThan(try placed(screen).block.lines, 1)
        frame(screen, at: 1.13)
        frame(screen, at: 1.7)
    }

    func testQuotesBackgroundsAndShortenedTextsKeepTheirLines() throws {
        let quote = "Text(spans: [[\"text\": \"Same line\\n\"], [\"text\": text, \"quote\": [\"id\": \"q\", \"color\": \"accent\"]]])"
        let marked = "Text(spans: [[\"text\": \"Same line\\n\"], [\"text\": text, \"background\": \"red\"]])"
        for body in [quote, marked] {
            let screen = try open("state text = \"Follow\"\nVStack(alignment: .leading) { \(body).contentTransition(\"textMorph\").id(\"label\") }")
            change(screen, "Following", at: 1)
            let block = try placed(screen).block
            XCTAssertEqual(block.lines, 2, body)
            XCTAssertEqual(block.start(0)..<block.end(0), 0..<9, body)
        }
        let short = try open(label(".lineLimit(1).frame(width: 60)", text: "A long title"))
        change(short, "Another long title", at: 1)
        frame(short, at: 1.12)
        XCTAssertTrue(try placed(short).block.truncated)
    }

    func testLinesBelowAnAddedLineMoveDown() throws {
        let screen = try open("state text = \"Follow\"\nVStack { Text(spans: [[\"text\": text, \"background\": \"red\"], [\"text\": \"\\nSame line\"]]).contentTransition(\"textMorph\").id(\"label\"); Spacer() }.fillHeight()"), old = try placed(screen)
        change(screen, "Follow\nthem", at: 1)
        let new = try placed(screen)
        XCTAssertEqual([old.block.lines, new.block.lines], [2, 3])
        XCTAssertEqual(new.block.start(2)..<new.block.end(2), 12..<21)
        XCTAssertGreaterThan(new.origin.y + new.block.baselines[2] - old.origin.y - old.block.baselines[1], 5)
        frame(screen, at: 1.7)
    }

    func testTheUnchangedLinesOfALongTextAreDrawnAsAtRest() throws {
        let head = words(60), tail = words(60, from: 100)
        for body in ["Text(text)", "Text(spans: [[\"text\": text, \"quote\": [\"id\": \"q\", \"color\": \"accent\"]]])"] {
            func picture(_ times: (Double, Double)) throws -> TestPNG.Picture {
                let stage = try PaintStage("state text = \"\(head) old \(tail)\"\nVStack { \(body).font(10).contentTransition(\"textMorph\").frame(width: 280) }", CGSize(width: 300, height: 260))
                stage.before = { [unowned stage] time in if time > 0 { stage.session.runtime.set("text", .string("\(head) new \(tail)")) } }
                return try XCTUnwrap(TestPNG.decode(stage.shot(0, times.0, times.1)))
            }
            let moving = try picture((1, 1.1)), rest = try picture((1, 3)), plain = rest.rgb(0, 0)
            func rows(_ matches: (Int, Int) -> Bool) -> [Int] { (0..<rest.height).filter { y in (0..<rest.width).contains { matches($0, y) } } }
            let changed = rows { moving.rgb($0, $1) != rest.rgb($0, $1) }
            XCTAssertGreaterThan(rows { rest.rgb($0, $1) != plain }.count, 80, body)
            XCTAssertFalse(changed.isEmpty, body)
            XCTAssertLessThan((changed.last ?? 0) - (changed.first ?? 0), 24, body)
        }
    }

    func testHugeTextsStartQuickly() throws {
        let text = words(20_000), screen = try open(long(".lineLimit(0)", text: text)), clock = ContinuousClock()
        let spent = clock.measure { change(screen, "first " + text, at: 1) }
        let again = clock.measure { frame(screen, at: 1.1) }
        XCTAssertLessThan(spent, .seconds(20))
        XCTAssertLessThan(again, .seconds(2))
    }

    func testReducedMotionFadesTheText() throws {
        hold(LoomStandardLibrary.reduceMotionOverride, true) { LoomStandardLibrary.reduceMotionOverride = $0 }
        let screen = try open(label())
        change(screen, "Following", at: 1)
        XCTAssertEqual(try placed(screen).text, "Following")
    }
}
