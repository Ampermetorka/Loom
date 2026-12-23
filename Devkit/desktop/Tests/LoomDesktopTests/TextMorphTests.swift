@testable import LoomDesktop
import LoomCompiler
import LoomCore
import XCTest

final class TextMorphTests: XCTestCase {
    private let size = CGSize(width: 300, height: 120)

    override func setUp() {
        super.setUp()
        prepareDesktopText()
    }

    private func open(_ source: String) throws -> Screen {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    private func change(_ screen: Screen, _ text: String, at time: Double) {
        screen.runtime.set("text", .string(text))
        screen.frame(size, scale: 1, time: time)
    }

    private func shown(_ screen: Screen) throws -> ShownContent {
        var found: ShownContent?
        screen.runtime.root.forEachDescendant { found = found ?? ($0.renderObject as? Look)?.changes }
        return try XCTUnwrap(found)
    }

    private func label(_ modifiers: String = "", text: String = "Follow") -> String {
        "state text = \"\(text)\"\nVStack { Text(text).font(20).contentTransition(\"textMorph\")\(modifiers).id(\"label\") }"
    }

    func testTheKeptLettersMoveAndTheNewOnesFadeIn() throws {
        let screen = try open(label())
        change(screen, "Following", at: 1)
        let morph = try XCTUnwrap(shown(screen).morph?.letters)
        XCTAssertNil(try shown(screen).swap)
        let start = morph.steps(at: 1)
        XCTAssertEqual(start.map(\.letter), Array(0..<6))
        XCTAssertTrue(start.allSatisfy { $0.isNew && $0.pose.opacity == 1 && $0.pose.x > 1 && $0.pose == start[0].pose })
        XCTAssertEqual(morph.steps(at: 1.2).count, 9)
        XCTAssertNotNil(screen.runtime.root)
        screen.frame(size, scale: 1, time: 1.2)
        XCTAssertNotNil(try shown(screen).morph)
        screen.frame(size, scale: 1, time: 1.4)
        XCTAssertNil(try shown(screen).morph)
    }

    func testEveryLetterStandsWhereTheTextDrawsIt() throws {
        let screen = try open(label(".frame(width: 100).lineLimit(0)", text: "one two three four"))
        change(screen, "one two four nine six", at: 1)
        let type = screen.type, e = try XCTUnwrap(screen.element(withId: "label")), placed = type.placed(e)
        var styles: [Span] = []
        let text = try XCTUnwrap(type.letters(placed, styles: &styles))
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
        let text = try XCTUnwrap(screen.type.letters(placed, styles: &styles)), centers = text.letters.indices.map { text.center(of: $0).x }
        XCTAssertEqual(text.letters.count, 5)
        XCTAssertEqual(centers, centers.sorted(by: >))
        XCTAssertGreaterThan(try XCTUnwrap(centers.last), placed.origin.x)
        XCTAssertLessThan(try XCTUnwrap(centers.first), placed.origin.x + placed.block.size.width)
        change(screen, "مرحبا بكم", at: 1)
        XCTAssertEqual(try XCTUnwrap(shown(screen).morph?.letters).steps(at: 1).filter { $0.isNew && $0.pose.opacity == 1 }.count, 5)
    }

    func testALigatureIsOneWideLetter() throws {
        let screen = try open(label(text: "fi")), placed = screen.type.placed(try XCTUnwrap(screen.element(withId: "label")))
        var styles: [Span] = []
        let text = try XCTUnwrap(screen.type.letters(placed, styles: &styles)), whole = try XCTUnwrap(placed.rects(0..<2).first)
        guard text.letters.count == 1 else { throw XCTSkip("The font has no ligature") }
        XCTAssertEqual(text.center(of: 0).x, whole.midX, accuracy: 0.01)
        let moving = try open(label(text: "five in the office"))
        change(moving, "office and five", at: 1)
        XCTAssertEqual(try XCTUnwrap(shown(moving).morph?.letters).steps(at: 1.05).filter { $0.isNew && $0.pose.opacity == 1 }.count, 5)
    }

    func testAnInterruptedMorphGoesOnFromTheShownLetters() throws {
        let screen = try open(label(".frame(width: 200)"))
        change(screen, "Following", at: 1)
        let first = try XCTUnwrap(shown(screen).morph?.letters)
        change(screen, "Follow", at: 1.15)
        let second = try XCTUnwrap(shown(screen).morph?.letters)
        let leaving = second.steps(at: 1.15).filter { !$0.isNew }.map(\.pose.opacity)
        XCTAssertEqual(leaving, first.steps(at: 1.15).suffix(3).map(\.pose.opacity))
        XCTAssertTrue(leaving.allSatisfy { $0 > 0 && $0 < 1 })
    }

    func testTextThatCannotBeSplitFades() throws {
        let marked = "state text = \"Follow\"\nVStack { Text { Span(text).background(.red) }.contentTransition(\"textMorph\") }"
        for source in [label(".glyphRange(0, 3)"), label(".lineLimit(1).frame(width: 30)"), marked] {
            let screen = try open(source)
            change(screen, "Following", at: 1)
            XCTAssertNil(try shown(screen).morph, source)
            XCTAssertNotNil(try shown(screen).swap, source)
        }
    }

    func testReducedMotionFadesTheText() throws {
        let known = LoomStandardLibrary.reduceMotionOverride
        defer { LoomStandardLibrary.reduceMotionOverride = known }
        LoomStandardLibrary.reduceMotionOverride = true
        let screen = try open(label())
        change(screen, "Following", at: 1)
        XCTAssertNil(try shown(screen).morph)
        XCTAssertNotNil(try shown(screen).swap)
    }
}
