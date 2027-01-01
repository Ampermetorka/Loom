import AppKit
import CoreText
import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class RenderedTextFindTests: XCTestCase {
    private var application: NSApplication?

    override func setUp() {
        super.setUp()
        application = NSApp
        if ProcessInfo.processInfo.environment["LOOM_WINDOWLESS_TESTS"] == "1" { XCTAssertNil(application) }
    }

    override func tearDown() {
        XCTAssertTrue(NSApp === application)
        super.tearDown()
    }

    private func view(_ source: String, height: CGFloat = 300) throws -> LoomView {
        XCTAssertTrue(NSApp === application)
        let document = try LoomCompiler.compile(source, trust: .app)
        let view = LoomView(document: document, frame: CGRect(x: 0, y: 0, width: 360, height: height), trust: .app, startsSources: false)
        view.updateNow()
        XCTAssertNil(view.window)
        XCTAssertTrue(NSApp === application)
        return view
    }

    private func text(_ source: String) throws -> LoomView {
        try view("VStack(alignment: .leading) { \(source) }")
    }

    func testUTF16LiteralCaseInsensitiveAndSegmentBoundaries() throws {
        let view = try text("""
        Text("A😀café .*[x] 😀").selectable().id("one")
        Text("CAFÉ").selectable().id("two")
        """)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertTrue(snapshot.isComplete)
        XCTAssertEqual(snapshot.segments.map(\.text), ["A😀café .*[x] 😀", "CAFÉ"])
        XCTAssertEqual(snapshot.matches("😀").map(\.range), [NSRange(location: 1, length: 2), NSRange(location: 14, length: 2)])
        XCTAssertEqual(snapshot.matches("café").count, 2)
        XCTAssertEqual(snapshot.matches(".*[x]").first?.range, NSRange(location: 8, length: 5))
        XCTAssertTrue(snapshot.matches("x] 😀CAFÉ").isEmpty)
        XCTAssertTrue(snapshot.matches("").isEmpty)
    }

    func testLiteralReplacementSplitsFindableTextWithoutChangingUnicodeOffsets() throws {
        let view = try text("""
        Text("left\u{fffc}right").selectable()
        Text("office café e\u{301} 😀").selectable()
        """)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertTrue(snapshot.isComplete)
        XCTAssertEqual(snapshot.segments.map(\.text), ["left", "right", "office café e\u{301} 😀"])
        XCTAssertEqual(snapshot.segments.prefix(2).map(\.sourceRange), [NSRange(location: 0, length: 4), NSRange(location: 5, length: 5)])
        XCTAssertTrue(snapshot.matches("leftright").isEmpty)
        XCTAssertTrue(snapshot.matches("\u{fffc}").isEmpty)
        let emoji = try XCTUnwrap(snapshot.matches("😀").first)
        XCTAssertEqual(emoji.range, NSRange(location: 15, length: 2))
    }

    func testLigaturesCombiningMarksAndWrappedRanges() throws {
        let view = try text("Text(\"office é 😀 first second third fourth\").font(size: 18).frame(width: 115).selectable()")
        let snapshot = view.renderedTextSnapshot()
        for query in ["f", "é", "😀"] {
            XCTAssertFalse(snapshot.matches(query).isEmpty, query)
        }
        XCTAssertEqual(snapshot.matches("first second third").count, 1)
    }

    func testTailHeadMiddleTruncationExcludesTokensAndUndrawnUTF16() throws {
        for mode in ["tail", "head", "middle"] {
            let view = try text("Text(\"PREFIX a long hidden middle SUFFIX\").font(size: 16).lineLimit(1).lineBreak(.\(mode)).frame(width: 125).selectable().id(\"t\")")
            let snapshot = view.renderedTextSnapshot()
            XCTAssertTrue(snapshot.matches("hidden").isEmpty)
            XCTAssertTrue(snapshot.matches("…").isEmpty)
            XCTAssertLessThan(snapshot.segments.reduce(0) { $0 + ($1.text as NSString).length }, 33)
            XCTAssertTrue(snapshot.segments.allSatisfy { !$0.text.contains("hidden") })
            if mode == "head" { XCTAssertFalse(snapshot.matches("SUFFIX").isEmpty); XCTAssertTrue(snapshot.matches("PREFIX").isEmpty) }
            if mode == "tail" { XCTAssertFalse(snapshot.matches("PREFIX").isEmpty); XCTAssertTrue(snapshot.matches("SUFFIX").isEmpty) }
        }
    }

    func testFindKeepsSourceOffsetsForWrappedAndTruncatedClusters() throws {
        let start = "L e\u{301} 👩🏽‍💻"
        let end = "R office 🚲"
        let padding = String(repeating: " wrap", count: 40)
        let content = start + padding + " hidden " + padding + " " + end
        for mode in ["wrap", "head", "middle", "tail"] {
            let limit = mode == "wrap" ? "" : ".lineLimit(1).lineBreak(.\(mode))"
            let view = try text("Text(\"\(content)\").font(size: 16)\(limit).frame(width: 260).selectable()")
            let snapshot = view.renderedTextSnapshot()
            XCTAssertTrue(snapshot.isComplete)
            XCTAssertEqual(snapshot.matches("hidden").count, mode == "wrap" ? 1 : 0)
            XCTAssertTrue(snapshot.matches("…").isEmpty)
            for (query, visible) in [("e\u{301}", mode != "head"), ("👩🏽‍💻", mode != "head"), ("office", mode != "tail"), ("🚲", mode != "tail")] {
                let hits = snapshot.matches(query)
                XCTAssertEqual(hits.count, visible ? 1 : 0, "\(mode) \(query)")
                if let hit = hits.first {
                    let segment = try XCTUnwrap(snapshot.segments.first { $0.id == hit.segmentID })
                    let range = NSRange(location: segment.sourceRange.location + hit.range.location, length: hit.range.length)
                    XCTAssertEqual(range, (content as NSString).range(of: query))
                }
            }
        }
    }

    func testQuotedTruncationDoesNotExposeTail() throws {
        let view = try text("Text(spans: [[\"text\": \"visible long quoted secret suffix\", \"quote\": [\"id\": \"q\", \"color\": \"accent\"]]]).lineLimit(1).frame(width: 80).selectable()")
        let snapshot = view.renderedTextSnapshot()
        XCTAssertFalse(snapshot.segments.isEmpty)
        XCTAssertTrue(snapshot.matches("secret").isEmpty)
        XCTAssertTrue(snapshot.matches("…").isEmpty)
    }

    func testInlineAndSpoilersAreSeparateBoundariesUntilRevealed() throws {
        let view = try text("""
        Text(spans: [["text": "ab"], ["text": "SECRET", "spoiler": true], ["text": "cd"], ["text": "INLINE", "emoji": "emoji"], ["text": "ef"]]).selectable().id("t")
        """)
        let before = view.renderedTextSnapshot()
        XCTAssertEqual(before.segments.map(\.text), ["ab", "cd", "ef"])
        for query in ["SECRET", "INLINE", "abcd", "cdef"] { XCTAssertTrue(before.matches(query).isEmpty) }
        let layer = try XCTUnwrap(view.element(id: "t")?.renderObject as? TextLayer)
        layer.reveal()
        XCTAssertFalse(view.isCurrent(before))
        let after = view.renderedTextSnapshot()
        XCTAssertEqual(after.matches("SECRET").count, 1)
        XCTAssertTrue(after.matches("INLINE").isEmpty)
        XCTAssertTrue(NSApp === application)
    }

    func testCollapsedHiddenOpacityAndTransparentInkExcluded() throws {
        let view = try view("""
        state expanded = false
        VStack(alignment: .leading) {
            Text("visible").selectable()
            if expanded { Text("collapsed").selectable() }
            VStack { Text("hidden child").selectable() }.hidden()
            VStack { Text("transparent parent").selectable() }.opacity(0)
            Text(spans: [["text": "before"], ["text": "invisible", "color": "#00000000"], ["text": "after"]]).selectable()
        }
        """)
        let snapshot = view.renderedTextSnapshot()
        for query in ["collapsed", "hidden", "transparent", "invisible", "beforeafter"] { XCTAssertTrue(snapshot.matches(query).isEmpty, "\(query): \(snapshot.segments.map(\.text))") }
        view.runtime.set("expanded", .bool(true))
        XCTAssertFalse(view.isCurrent(snapshot))
        XCTAssertEqual(view.renderedTextSnapshot().omissions, [.pendingUpdate])
        view.updateNow()
        XCTAssertEqual(view.renderedTextSnapshot().matches("collapsed").count, 1)
    }

    func testClippingExcludesUndrawnLines() throws {
        let view = try view("""
        VStack(alignment: .leading) {
            ZStack(alignment: .topLeading) {
                Text("visible\nhidden").font(size: 16).selectable().id("t")
            }.frame(width: 100, height: 16).clip().id("clip")
        }
        """)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertFalse(snapshot.matches("visible").isEmpty)
        XCTAssertTrue(snapshot.matches("hidden").isEmpty)
    }

    func testASnapshotKeepsTheSelection() throws {
        let view = try text("Text(\"cat cat\").selectable().id(\"t\")")
        let element = try XCTUnwrap(view.element(id: "t"))
        view.setTextSelection(element, NSRange(location: 0, length: 3))
        let snapshot = view.renderedTextSnapshot()
        XCTAssertEqual(snapshot.matches("cat").count, 2)
        XCTAssertEqual(view.selectedText, "cat")
        XCTAssertEqual(view.selectedTextRange, NSRange(location: 0, length: 3))
        XCTAssertTrue(view.isCurrent(snapshot))
    }

    func testAReplacedTextEndsTheSnapshot() throws {
        let view = try view("state value = \"old target\"\nVStack { Text(value).selectable().id(\"t\") }")
        let snapshot = view.renderedTextSnapshot()
        XCTAssertEqual(snapshot.matches("target").count, 1)
        view.runtime.set("value", .string("new text"))
        XCTAssertFalse(view.isCurrent(snapshot))
        view.updateNow()
        XCTAssertFalse(view.isCurrent(snapshot))
        XCTAssertTrue(view.renderedTextSnapshot().matches("target").isEmpty)
    }

    func testLazyListsReportIncompleteAndRecycleIDs() throws {
        let view = try view("""
        state items = range(0, 1000)
        ScrollView { List(spacing: 0) {
            for i in items key i { Text("row \\(i)").frame(height: 30).selectable().id("row_\\(i)") }
        } }.id("scroll")
        """, height: 100)
        let snapshot = view.renderedTextSnapshot()
        XCTAssertTrue(snapshot.omissions.contains(.unrealizedContent))
        XCTAssertTrue(snapshot.matches("row 999").isEmpty)
        XCTAssertFalse(snapshot.matches("row 0").isEmpty)
        XCTAssertTrue(view.reveal(id: "row_999", animated: false, flash: false))
        XCTAssertFalse(view.isCurrent(snapshot))
        let next = view.renderedTextSnapshot()
        XCTAssertFalse(next.matches("row 999").isEmpty)
    }

    func testFlattenedTextIsSearchableWithoutRebuildingLayout() throws {
        let view = try view("""
        ScrollView { List { for i in range(0, 3) key i {
            VStack(alignment: .leading) { Text("flat \\(i)").id("text_\\(i)") }.padding(8)
        } } }
        """)
        let layouts = view.textSystem.layouts
        let passes = view.renderPasses
        let snapshot = view.renderedTextSnapshot()
        XCTAssertFalse(snapshot.matches("flat 0").isEmpty)
        XCTAssertEqual(view.textSystem.layouts, layouts)
        XCTAssertEqual(view.renderPasses, passes)
    }

    func testCachedDrawnBoxRemainsSearchableWhenImageIsUnchanged() throws {
        let view = try view("""
        state label = "first"
        VStack {
            HStack(spacing: 0) { Text("needle").padding(h: 4) }.justify(.center).frame(minWidth: 80, height: 24).background(.accent).cornerRadius(12, curve: "drawn").accessibility(label).id("box")
        }
        """)
        let flat = try XCTUnwrap(view.element(id: "box")?.renderObject as? LoomLayer)
        let original = try XCTUnwrap(flat.contents)
        XCTAssertEqual(view.renderedTextSnapshot().matches("needle").count, 1)
        view.runtime.set("label", .string("second"))
        view.updateNow()
        XCTAssertTrue(flat.contents as AnyObject === original as AnyObject)
        XCTAssertEqual(view.renderedTextSnapshot().matches("needle").count, 1)
    }

    func testBoundedSnapshotReportsOmittedWork() throws {
        let view = try text("Text(\"more glyphs than the budget\").selectable()")
        let snapshot = view.renderedTextSnapshot(maximumGlyphs: 2)
        XCTAssertTrue(snapshot.omissions.contains(.limitExceeded))
        XCTAssertTrue(snapshot.segments.isEmpty)

        let styled = try text("""
        Text(spans: [["text": "ab"], ["text": "cd", "color": "#ff0000"]]).selectable()
        """)
        let partial = styled.renderedTextSnapshot(maximumGlyphs: 2)
        XCTAssertTrue(partial.omissions.contains(.limitExceeded))
        XCTAssertEqual(partial.segments.map(\.text), ["ab"])
    }
}
