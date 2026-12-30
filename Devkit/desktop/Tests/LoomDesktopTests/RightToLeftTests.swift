@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
@_spi(LoomTools) import LoomUI
import XCTest

final class RightToLeftTests: XCTestCase {
    private var type: Typesetter!

    override func setUpWithError() throws {
        prepareDesktopText()
        type = try Typesetter(palette: Palette(file: nil, name: "Day"), images: Images(icons: nil, media: nil))
    }

    private func text(_ source: String) throws -> Element {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("VStack(alignment: .leading) { \(source) }"), measurer: type)
        func find(_ e: Element) -> Element? { e.kind == .text ? e : e.children.lazy.compactMap(find).first }
        return try XCTUnwrap(find(session.layout(in: CGSize(width: 400, height: 200))))
    }

    func testLinksOfAHebrewLineReadFromRightToLeft() throws {
        let line = try text("Text(spans: [[\"text\": \"אחד \", \"link\": \"1\"], [\"text\": \"שתיים\", \"size\": 17, \"link\": \"2\"], [\"text\": \" שלוש\", \"link\": \"3\"]])")
        let frames = type.links(line).map(\.frame)
        guard frames.count == 3 else { return XCTFail("\(frames)") }
        XCTAssertGreaterThan(frames[0].minX, frames[1].maxX - 1)
        XCTAssertGreaterThan(frames[1].minX, frames[2].maxX - 1)
    }

    func testAPictureAndASpoilerFollowTheDisplayedWords() throws {
        let line = try text(#"Text(spans: [["text": "ראשון ", "link": "open"], ["text": "*", "image": "check"], ["text": " שני", "spoiler": true]])"#)
        let placed = type.placed(line), marks = placed.content.marks
        let hidden = try XCTUnwrap(marks.first { $0.spoiler })
        let spoiler = try XCTUnwrap(placed.rects(hidden.start..<hidden.end).first)
        let link = try XCTUnwrap(type.links(line).first).frame
        var picture = CGRect.null
        placed.block.forEachImageRect(marks, origin: { _ in placed.origin }) { name, rect, _ in
            if name == "check" { picture = rect }
        }
        XCTAssertFalse(picture.isEmpty)
        XCTAssertLessThanOrEqual(spoiler.maxX, picture.minX + 0.01)
        XCTAssertLessThanOrEqual(picture.maxX, link.minX + 2.01)
        XCTAssertTrue(type.marks(line, at: CGPoint(x: spoiler.midX, y: spoiler.midY)).contains { $0.spoiler })
        XCTAssertFalse(type.marks(line, at: CGPoint(x: link.midX, y: link.midY)).contains { $0.spoiler })
    }

    func testNaturalAlignmentCountsAnyRun() throws {
        let element = try text(#"Text("abc שלום").textAlign(.natural)"#)
        let block = type.block(element, width: 400)
        XCTAssertTrue(block.isRightToLeft(0))
    }

    func testNumbersSignsAndBracketsOfAMessageStandInReadingOrder() {
        let shaper = HostTextShaper(), styles = [400.0, 700].map { shaper.style(Face(family: Palette.system, size: 14, weight: $0)) }
        let expected = [("النتيجة 3-2", "2-3 ةجيتنلا"), ("خصم 50%", "%50 مصخ"), ("السعر 20$ فقط", "طقف $20 رعسلا"), ("12:30-14:00 مساء", "ءاسم 12:30-14:00"),
                        ("שלום, John (Smith)!", "!John (Smith) ,םולש"), ("abc (שלום) 12", "abc (םולש) 12"), ("\u{200F}iPhone 15!", "!iPhone 15\u{200F}"), ("price 20$", "price 20$")]
        XCTAssertEqual(shaper.readingParts(of: "א\0\u{301}\nb").last?.end, 5)
        for (text, shown) in expected {
            let source = text as NSString
            for cut in 0..<source.length {
                let runs = [LoomClusterText.Run(source.substring(to: cut), style: styles[0]), .init(source.substring(from: cut), style: styles[1])]
                let line = LoomClusterText(runs, shaper: shaper).breaker().rest(at: 0)
                let letters = line.glyphs.map { $0.isRightToLeft ? String(source.substring(with: $0.range).reversed()) : source.substring(with: $0.range) }
                XCTAssertEqual(letters.joined(), shown, "\(cut)")
            }
        }
    }

    func testAMessageIsDrawnLikeTheSameWordsOnAnyScreen() throws {
        DesktopStage.install()
        addTeardownBlock { LoomView.makeSurface = nil }
        func picture(_ spans: String, _ text: String? = nil) throws -> Data {
            let source = "VStack(alignment: .leading) { Text(\(spans)).font(size: 20) }.padding(10)"
            let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 640, height: 50), state: [:])
            if let text {
                let layout = try XCTUnwrap(LoomCoreTextBackend.Label(text, font: .systemFont(ofSize: 20)).layout(width: 620)).withFixedColors()
                let hosted = HostedText(layout, generation: 1, palette: screen.painter.palette)
                screen.type.hostedText = { _ in hosted }
            }
            return try pictureData(screen, ["--scale", "2"])
        }
        var texts = ["النتيجة 3-2", "خصم (50%)", "שלום (John)!", "שלום (12) [3]?!", "abc (שלום) 12", "Hello, John (Smith)!", "خصم (٥٠٪)", "الأسعار 50%، 20%، 10%", "في (2024)، (2025)"]
        #if os(Linux)
        let parts = "خصم مُحَمَّد שלום קָפֶה John cafe\u{301} 50% ٥٠٪ $20 ٢٠ 3-2 ١٢:٣٠ (50%) (٢٠) [John] @durov".components(separatedBy: " "), signs = ["", "", "", "،", ",", ".", "!", "؟", "٪", " -", ":"]
        func word(_ seed: Int, _ place: Int) -> String { parts[seed * (place * 7 + 3) % parts.count] + signs[seed * (place + 5) % signs.count] }
        for seed in 1...100 { texts.append((0...seed % 5).map { word(seed, $0) }.joined(separator: " ")) }
        #endif
        for text in texts {
            XCTAssertEqual(try picture("spans: [[\"text\": \"\(text)\"]]", text), try picture("\"\(text)\""), text)
        }
    }

    func testALetterAddedToAMessageTurnsTheSignBeforeIt() {
        let shaper = HostTextShaper(), styles = [400.0, 700].map { shaper.style(Face(family: Palette.system, size: 14, weight: $0)) }
        func breaker(_ runs: [String], after earlier: LoomClusterBreaker? = nil) -> LoomClusterBreaker {
            LoomClusterText(zip(runs, styles).map { .init($0, style: $1) }, shaper: shaper).breaker(growing: earlier)
        }
        let first = breaker(["ab אב!", " "]), grown = breaker(["ab אב!", " ג"], after: first)
        XCTAssertEqual(first.rest(at: 0).glyphs.map(\.range.location), [0, 1, 2, 4, 3, 5, 6])
        XCTAssertEqual(grown.rest(at: 0).glyphs.map(\.range.location), [0, 1, 2, 7, 6, 5, 4, 3])
        XCTAssertEqual(grown.unchangedBreakLength, 5)
        XCTAssertEqual(breaker(["ab אב!", " c"], after: first).unchangedBreakLength, 6)
    }

    func testASelectionAcrossBothDirectionsHasSeparateBoxes() throws {
        let block = type.block(try text("Text(\"one שלום two\")"), width: 400)
        let from = "one ".utf8.count + 4, to = "one שלום tw".utf8.count
        XCTAssertEqual(block.rects(from, to).count, 2)
        XCTAssertEqual(type.block(try text("Text(\"one two\")"), width: 400).rects(1, 5).count, 1)
    }
}
