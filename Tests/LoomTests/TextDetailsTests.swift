#if canImport(AppKit) && canImport(CoreText)
import XCTest
@testable import LoomCore

final class TextDetailsTests: XCTestCase {
    private typealias Ask = (_ source: Value, _ font: Value, _ extent: Value, _ fonts: LoomTextFontProvider?) -> Value

    private let queries: [(name: String, ask: Ask)] = [
        ("clusters", { source, font, extent, fonts in LoomTextMeasure.query("text.clusters", [source, font, extent], environment: fonts) }),
        ("cut clusters", { source, font, extent, fonts in LoomTextMeasure.query("text.clusters", [source, font, extent, 1], environment: fonts) }),
        ("lines", { source, font, extent, _ in LoomTextMeasure.query("text.lines", [source, font, extent]) }),
        ("ink", { source, font, extent, _ in LoomTextMeasure.query("text.ink", [source, font, extent]) }),
        ("font", { _, font, _, _ in LoomTextMeasure.query("text.font", [font]) }),
    ]

    private let sources: [Value] = [
        .null, "", 8, "office", "caf\u{e9}", "cafe\u{301}", "Привет, мир", "\u{5e9}\u{5dc}\u{5d5}\u{5dd} 12", "👨‍👩‍👧 family", "one\ntwo",
        [["text": "12"], ["text": ".50", "size": 9]], ["plain", ["text": " styled", "style": "title"]], [["text": "caf\u{e9}"]], [["text": "cafe\u{301}"]],
    ]

    private let fonts: [Value] = [
        .null, 13, .double(.nan), ["size": 13], ["size": 13, "weight": "bold"], ["size": 13, "kern": 2], ["size": 13, "truncation": "middle"],
        ["size": 13, "name": "Menlo-Regular"], ["style": "title"], ["style": "title", "size": 13], ["style": "body"],
    ]

    override func tearDown() {
        LoomTextMeasure.setHostFont(nil)
        super.tearDown()
    }

    func testRememberedAnswersAreThoseOfANewMeasurement() {
        for provider in [Fonts(), nil] {
            for (name, ask) in queries {
                for extent: Value in [.null, 60, 2] {
                    let questions = sources.flatMap { source in fonts.map { (source: source, font: $0) } }
                    let measured = questions.map { question -> Value in
                        LoomTextMeasure.details = TextDetails()
                        return ask(question.source, question.font, extent, provider)
                    }
                    LoomTextMeasure.details = TextDetails()
                    for index in questions.indices {
                        for _ in 0..<2 {
                            XCTAssertEqual(ask(questions[index].source, questions[index].font, extent, provider), measured[index], "\(name) \(questions[index]) \(extent)")
                        }
                    }
                    XCTAssertEqual(questions.map { ask($0.source, $0.font, extent, provider) }, measured, "\(name) \(extent)")
                }
            }
        }
    }

    func testAKnownAnswerIsNotMeasuredAgainUntilTheHostFontChanges() throws {
        let questions: [(name: String, args: [Value])] = [
            ("text.clusters", ["8", 13, 40, 1]), ("text.lines", ["8", 13, 40]), ("text.ink", ["8", 13, 2]), ("text.font", [13]), ("text.measure", ["8", 13]),
            ("text.size", ["8", 13]), ("text.drawingSize", ["8", 13]), ("text.containerSize", ["8", 13]), ("text.frames", ["8", 13, 40]),
        ]
        func answers() -> [Value] { questions.map { LoomTextMeasure.query($0.name, $0.args) } }
        for (index, question) in questions.enumerated() { LoomTextMeasure.details.keep(.int(index), for: try XCTUnwrap(TextDetails.Question(question.name, question.args))) }
        XCTAssertEqual(answers(), questions.indices.map(Value.int))
        LoomTextMeasure.setHostFont(nil)
        for (index, answer) in answers().enumerated() { XCTAssertNotEqual(answer, .int(index)) }
    }

    func testANamedStyleIsMeasuredAgainWhenItsFontChanges() {
        let provider = Fonts()
        for (source, font) in [("ill", ["style": "title"]), ([["text": "ill", "style": "title"]], 13)] as [(Value, Value)] {
            provider.family = "Georgia"
            let first = LoomTextMeasure.query("text.clusters", [source, font], environment: provider)
            provider.family = "Menlo"
            XCTAssertNotEqual(LoomTextMeasure.query("text.clusters", [source, font], environment: provider), first)
        }
    }

    func testTheMemoryIsBoundedAndUsedAnswersStay() throws {
        for (count, most) in [(1, TextDetails.capacity), (100, TextDetails.recordLimit / 100 + 1)] {
            var details = TextDetails()
            let used = try XCTUnwrap(TextDetails.Question("text.font", [.double(.nan)]))
            details.keep(1, for: used)
            for index in 0..<(most * 5) {
                details.keep(.list(Array(repeating: 1, count: count)), for: try XCTUnwrap(TextDetails.Question("text.lines", [.int(index), 13])))
                XCTAssertEqual(details.answer(to: used), 1)
                XCTAssertLessThanOrEqual(details.records, TextDetails.recordLimit)
                XCTAssertLessThanOrEqual(max(details.recent.count, details.earlier.count), most)
            }
            XCTAssertNil(details.answer(to: try XCTUnwrap(TextDetails.Question("text.lines", [0, 13]))))
        }
    }

    func testTheLettersOfAHundredNamesAreKept() throws {
        var details = TextDetails()
        let questions = try (0..<100).map { try XCTUnwrap(TextDetails.Question("text.clusters", [.int($0), 13])) }
        for question in questions { details.keep(.list(Array(repeating: 1, count: 40)), for: question) }
        for question in questions { XCTAssertNotNil(details.answer(to: question)) }
    }

    func testLongTextsAndLongAnswersAreNotKept() throws {
        let span: Value = ["text": "a"]
        XCTAssertNotNil(TextDetails.Question("text.clusters", [.string(String(repeating: "a", count: TextDetails.byteLimit)), 13]))
        XCTAssertNil(TextDetails.Question("text.clusters", [.string(String(repeating: "a", count: TextDetails.byteLimit + 1)), 13]))
        XCTAssertNotNil(TextDetails.Question("text.clusters", [.list(Array(repeating: span, count: TextDetails.spanLimit)), 13]))
        XCTAssertNil(TextDetails.Question("text.clusters", [.list(Array(repeating: span, count: TextDetails.spanLimit + 1)), 13]))
        var details = TextDetails()
        for count in [TextDetails.answerLimit, TextDetails.answerLimit + 1] {
            let question = try XCTUnwrap(TextDetails.Question("text.clusters", [.int(count), 13]))
            details.keep(.list(Array(repeating: 1, count: count)), for: question)
            XCTAssertEqual(details.answer(to: question) == nil, count > TextDetails.answerLimit)
        }
    }
}
#endif
