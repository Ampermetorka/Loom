import XCTest
@testable import LoomUI

final class TextCheckingSessionTests: XCTestCase {
    func testRecordEditShiftsUnionsAndDefersWhileComposing() {
        var session = LoomTextCheckingSession()
        session.recordEdit(range: NSRange(location: 10, length: 3), delta: 3, textLength: 20)
        XCTAssertEqual(session.pendingRange, NSRange(location: 10, length: 3))

        session.recordEdit(range: NSRange(location: 2, length: 4), delta: 2, textLength: 22)
        XCTAssertEqual(session.pendingRange, NSRange(location: 2, length: 13))

        session.recordEdit(range: NSRange(location: 0, length: 1), delta: -10, textLength: 12)
        XCTAssertEqual(session.pendingRange, NSRange(location: 0, length: 12))

        XCTAssertNil(session.takePendingRange(isComposing: true))
        XCTAssertEqual(session.pendingRange, NSRange(location: 0, length: 12))

        let taken = session.takePendingRange(isComposing: false)
        XCTAssertEqual(taken, NSRange(location: 0, length: 12))
        XCTAssertNil(session.pendingRange)
    }

    func testClassifyResultsSkipsActiveCaretWordAndFlagsGrammarDetails() {
        var session = LoomTextCheckingSession()
        let flags = session.classifyResults(
            [
                .spelling(NSRange(location: 0, length: 4)),
                .spelling(NSRange(location: 5, length: 5)),
                .spelling(NSRange(location: 20, length: 4)),
                .grammar(range: NSRange(location: 11, length: 8), details: [
                    NSRange(location: 1, length: 3),
                    NSRange(location: 7, length: 5),
                    NSRange(location: 9, length: 2)
                ])
            ],
            activeCaret: 10,
            textLength: 18
        )

        XCTAssertEqual(session.skippedRange, NSRange(location: 5, length: 5))
        XCTAssertEqual(flags, [
            LoomTextCheckingSession.Flag(range: NSRange(location: 0, length: 4), mark: .spelling),
            LoomTextCheckingSession.Flag(range: NSRange(location: 12, length: 3), mark: .grammar)
        ])

        XCTAssertNil(session.takeRecheckSkippedRange(selection: NSRange(location: 5, length: 0)))
        XCTAssertNil(session.takeRecheckSkippedRange(selection: NSRange(location: 10, length: 0)))
        XCTAssertEqual(session.skippedRange, NSRange(location: 5, length: 5))

        let recheckSelected = session.takeRecheckSkippedRange(selection: NSRange(location: 6, length: 2))
        XCTAssertEqual(recheckSelected, NSRange(location: 5, length: 5))
        XCTAssertNil(session.skippedRange)

        _ = session.classifyResults([.spelling(NSRange(location: 3, length: 4))], activeCaret: 4, textLength: 10)
        XCTAssertEqual(session.takeRecheckSkippedRange(selection: NSRange(location: 8, length: 0)), NSRange(location: 3, length: 4))

        _ = session.classifyResults([.spelling(NSRange(location: 3, length: 4))], activeCaret: 4, textLength: 10)
        session.recordEdit(range: NSRange(location: 1, length: 1), delta: 1, textLength: 11)
        session.reset()
        XCTAssertNil(session.pendingRange)
        XCTAssertNil(session.skippedRange)
    }

    func testTypingSubstitutionKinds() {
        let allOn = LoomTextCheckingSession.SubstitutionSettings(quote: true, dash: true, correction: true, replacement: true)
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: "", settings: allOn), [])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: "\"", settings: allOn), [.quote, .dash])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: "'", settings: allOn), [.quote, .dash])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: " ", settings: allOn), [.dash, .correction, .replacement])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: ",", settings: allOn), [.dash, .correction, .replacement])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: "a", settings: allOn), [.dash])

        let onlyQuote = LoomTextCheckingSession.SubstitutionSettings(quote: true, dash: false, correction: false, replacement: false)
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: " ", settings: onlyQuote), [])
        XCTAssertEqual(LoomTextCheckingSession.typingSubstitutionKinds(for: "\"", settings: onlyQuote), [.quote])
    }
}
