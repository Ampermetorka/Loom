import XCTest
import LoomApp; @testable import LoomCore

final class MarkdownLabelTests: XCTestCase {
    func testAdjacentLinksKeepDistinctTargetSpellings() {
        let first = "https://example.test/caf\u{e9}"
        let second = "https://example.test/cafe\u{301}"
        let source = "[🌐](\(first))[B](\(second))[!](\(second))"
        let spans: Value = .list([.record(["text": "🌐", "link": .string(first)]),
                                  .record(["text": "B", "link": .string(second)]),
                                  .record(["text": "!", "link": .string(second)])])
        let marked = LoomSpans.parse(.list([.string(source)]), markdown: LoomMarkdown.linksOnly, boldInk: nil)
        for links in [LoomMarkdown.parse(source).links, LoomRichMarkdown.parse(source).links, LoomSpans.parse(spans).links, marked.links] {
            XCTAssertEqual(links.map(\.range), [NSRange(location: 0, length: 2), NSRange(location: 2, length: 2)])
            XCTAssertEqual(links.map { Array($0.target.utf8) }, [Array(first.utf8), Array(second.utf8)])
        }
    }

    func testRunsOfBoldAndLinksAreTheLongestPiecesWithOneMark() {
        struct Mark: Equatable {
            var weight: String?
            var link: String?
        }
        let parts = ["a", "é", "👍", " ", "**", "**", "**", "*", "[", "](", ")", "[b](u)", "[b](u)", "[c **d** e](v)", "[**](w)", "\\", "text"]
        var state: UInt64 = 7
        var marked = 0
        for _ in 0 ..< 3_000 {
            var source = ""
            for _ in 0 ..< 9 {
                state = state &* 6_364_136_223_846_793_005 &+ 1
                source += parts[Int(state >> 33) % parts.count]
            }
            for mode in ["medium", LoomMarkdown.linksOnly] { for linkWeight in ["", "medium", "bold"] {
                let parsed = LoomMarkdown.parse(source, bold: mode != LoomMarkdown.linksOnly)
                let rich = LoomSpans.parse(.list([.string(source)]), markdown: mode, boldInk: nil, linkWeight: linkWeight)
                let expected = (0 ..< parsed.string.utf16.count).map { unit in
                    let link = parsed.links.first { NSLocationInRange(unit, $0.range) }?.target
                    let isBold = parsed.bold.contains { NSLocationInRange(unit, $0) }
                    return Mark(weight: link != nil && !linkWeight.isEmpty ? linkWeight : isBold ? mode : nil, link: link)
                }
                XCTAssertEqual(rich.string, parsed.string, source)
                XCTAssertEqual(rich.runs.flatMap { Array(repeating: Mark(weight: $0.weight, link: $0.link), count: $0.length) }, expected, source)
                for (run, next) in zip(rich.runs, rich.runs.dropFirst()) {
                    XCTAssertEqual(NSMaxRange(run.range), next.location, source)
                    XCTAssertNotEqual(Mark(weight: run.weight, link: run.link), Mark(weight: next.weight, link: next.link), source)
                }
                marked += rich.runs.count > 1 ? 1 : 0
            } }
        }
        XCTAssertGreaterThan(marked, 5_000)
    }

    func testANewMarkdownModeDropsTheEarlierBoldColour() {
        let coloured = Value.record(["weight": .string("bold"), "color": .string("#ff0000")])
        for plain in [Value.bool(true), .string("medium")] {
            var style = Style()
            style.apply(.markdown, coloured)
            XCTAssertNotNil(style.markdownInk)
            style.apply(.markdown, plain)
            XCTAssertNil(style.markdownInk)
        }
    }
}
