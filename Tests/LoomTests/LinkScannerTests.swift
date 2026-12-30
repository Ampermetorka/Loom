import XCTest
@testable import LoomCore

final class LinkScannerTests: XCTestCase {
    private func detected(_ text: String, mentions: Bool = false, hashtags: Bool = false, commands: Bool = false) -> [String] {
        detectedTextLinks(in: text, mentions: mentions, hashtags: hashtags, commands: commands).map(\.text)
    }

    func testMixedCaseTONLinksKeepTheirSpellingAndRanges() {
        let links = ["MyWallet.ToN", "TG://?id=AbC", "tC://?domain=Alice"]
        let text = "🌍 " + links.joined(separator: ", ") + "."
        let found = detectedTextLinks(in: text).sorted { $0.range.location < $1.range.location }
        XCTAssertEqual(found.map(\.text), links)
        XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) })
    }

    func testTONConnectLinksTakePriorityOverDomainsInsideTheirQueries() {
        let links = ["before.ton", "tc://?domain=Alice.ton&endpoint=localhost:8080", "tG://?domain=Bob.ToN&v=2", "after.ton"]
        let text = "🌍 " + links.joined(separator: " ")
        let found = detectedTextLinks(in: text).sorted { $0.range.location < $1.range.location }
        XCTAssertEqual(found.map(\.text), links)
        XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) })
    }

    func testTONConnectLinksKeepTheirExistingQueryAndStandaloneDomainOrder() {
        let cases: [(String, [String])] = [
            ("tc://?id=a)b", ["tc://?id=a)b"]),
            ("tc://?id=abc after.ton", ["after.ton", "tc://?id=abc"]),
        ]
        for (text, links) in cases {
            let found = detectedTextLinks(in: text)
            XCTAssertEqual(found.map(\.text), links, text)
            XCTAssertEqual(found.map(\.range), links.map { (text as NSString).range(of: $0) }, text)
        }
    }

    func testTONConnectLinksKeepSeparateDomainsAcrossLinkBreaks() {
        for separator in ["，", "。", "<", "\"", "«", ")(", "]["] {
            let text = "🌍 tc://?domain=Alice.ton\(separator)other.ton"
            let source = text as NSString
            let separatorRange = source.range(of: separator)
            let domain = source.range(of: "other.ton")
            let found = detectedTextLinks(in: text)
            XCTAssertTrue(found.contains { $0.range == domain && $0.text == "other.ton" }, text)
            XCTAssertFalse(found.contains { $0.range.location < separatorRange.location && $0.range.upperBound > separatorRange.upperBound }, text)
        }
    }

    func testLinksTakePriorityOverMentionsAndHashtags() {
        XCTAssertEqual(detected("Check https://t.me/alice/#tag and @bob #swift /start and https://example.com/@carol", mentions: true, hashtags: true, commands: true).sorted(),
                       ["#swift", "/start", "@bob", "https://example.com/@carol", "https://t.me/alice/#tag"])
        XCTAssertEqual(detected("john@example.com", mentions: true), ["john@example.com"])
    }

    func testHashtagsAndCommandsKeepSupplementaryLettersInUTF16Ranges() {
        let text = "😊 #𠮷野家 #東京𠮷! /𠮷 #cafe\u{301}😄 @alice𠮷"
        let links = detectedTextLinks(in: text, mentions: true, hashtags: true, commands: true)
        let expected = ["#𠮷野家", "#東京𠮷", "/𠮷", "#cafe\u{301}", "@alice"]
        XCTAssertEqual(links.map(\.text), expected)
        XCTAssertEqual(links.map(\.range), expected.map { (text as NSString).range(of: $0) })
    }

    func testKeycapEmojiAreNotHashtags() {
        XCTAssertEqual(detected("Press #️⃣ now", hashtags: true), [])
        XCTAssertEqual(detected("Press *️⃣ or 5️⃣", hashtags: true), [])
        XCTAssertEqual(detected("Use #tag\u{fe0f}\u{20e3} now", hashtags: true), ["#tag\u{fe0f}\u{20e3}"])
        XCTAssertEqual(detected("Use #cafe\u{301} now", hashtags: true), ["#cafe\u{301}"])
        XCTAssertEqual(detected("Use #葛\u{e0100}城 now", hashtags: true), ["#葛\u{e0100}城"])
    }

    func testLinkRunsSplitTextAroundLinks() {
        let runs = textLinkRuns(in: "Site: https://example.com/a, mail john@example.com!")
        XCTAssertEqual(runs.map(\.text), ["Site: ", "https://example.com/a", ", mail ", "john@example.com", "!"])
        XCTAssertEqual(runs.map(\.linked), [false, true, false, true, false])
    }

    func testEarlierColonsDoNotHideLinksWithoutADot() {
        XCTAssertEqual(detected("Wallet: tc://?domain=Alice"), ["tc://?domain=Alice"])
        #if !canImport(ObjectiveC)
        let cases: [(String, [String])] = [
            ("Wiki: http://localhost/x", ["http://localhost/x"]),
            (":) tg://settings", ["tg://settings"]),
            ("From: Anna, re: the wiki: http://localhost/x", ["http://localhost/x"]),
            ("cc:a/b tg://settings", ["tg://settings"]),
            ("Wiki: a/b, note: c//d", []),
        ]
        for (text, expected) in cases { XCTAssertEqual(detected(text), expected, text) }
        let runs = textLinkRuns(in: "Open: tg://resolve?domain=durov")
        XCTAssertEqual(runs.map(\.text), ["Open: ", "tg://resolve?domain=durov"])
        XCTAssertEqual(runs.map(\.linked), [false, true])
        #endif
    }

    func testTheTextOfEachLinkIsThatOfItsRange() {
        let piece = "👨‍👩‍👧 é #тег😀 @name, 𝒳 https://example.com/путь/😀?q=1 e\u{301} site.рф /go 中文 a.b@mail.org "
        let text = String(repeating: piece, count: 40)
        let links = detectedTextLinks(in: text, mentions: true, hashtags: true, commands: true)
        XCTAssertGreaterThan(links.count, 200)
        for link in links { XCTAssertEqual(link.text, (text as NSString).substring(with: link.range)) }
    }
}
