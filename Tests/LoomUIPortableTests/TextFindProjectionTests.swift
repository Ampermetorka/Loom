import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class TextFindProjectionTests: XCTestCase {
    private final class Live: LoomEnvironment {
        let loomLocale = Locale(identifier: "ar_EG")
        let loomTimeZone = TimeZone(secondsFromGMT: 12_600)!
        var asked = 0

        func localized(_ key: String) -> String {
            asked += 1
            return "live \(key)"
        }

        func formatted(_ key: String, _ args: [Value]) -> String? {
            asked += 1
            return "live \(key)"
        }
    }

    private func environment(_ projection: LoomTextFindProjection, functions: [String] = [], live: LoomEnvironment? = nil) -> LoomFindProjectionEnvironment {
        LoomFindProjectionEnvironment(functions: functions, projection: projection, live: live)
    }

    private func found(_ query: String, in source: String, _ projection: LoomTextFindProjection) throws -> (matches: Int, asked: Int) {
        let document = try LoomCompiler.compile(source), live = Live()
        let session = LoomLayoutSession(document: document, measurer: FixedTextMeasurer(), environment: live, trust: .app, visibleRowsOnly: true), runtime = session.runtime
        _ = runtime.flush()
        _ = session.engine.placePage(runtime, in: CGSize(width: 200, height: 200), realizedRowsOnly: true)
        let list = try XCTUnwrap(runtime.lazyForEaches.first), page = try XCTUnwrap(runtime.pageSession), asked = live.asked, text = FixedTextMeasurer()
        var opened = try XCTUnwrap(page.handle?.observe([.string("findOpen"), .int(Int(list.node)), .string(query), .null, .bool(true)]))
        let id = try XCTUnwrap(opened.count())
        var reply = try XCTUnwrap(page.searchRows([.string("findRows"), .int(id), .int(64)], environment: environment(projection, functions: document.functions, live: live), text: text))
        _ = reply.byte()
        XCTAssertEqual(reply.count(), 5)
        return (try XCTUnwrap(reply.count()), live.asked - asked)
    }

    func testRowsAreReadWithTheWordsOfTheSearch() throws {
        let source = "ScrollView { List { for i in range(0, 5) key i { VStack { Text(l10n(\"title\")); Text(l10n(\"count\", i)) } } } }"
        var keys: [String] = []
        let projection = LoomTextFindProjection(localize: { key, arguments in
            keys.append(key)
            return arguments.isEmpty ? "Title" : "\(arguments[0].text) items"
        })
        let counted = try found("3 items", in: source, projection)
        XCTAssertEqual(counted.matches, 1)
        XCTAssertEqual(counted.asked, 0)
        XCTAssertEqual(Set(keys), ["title", "count"])
        XCTAssertEqual(try found("Title", in: source, projection).matches, 5)
    }

    func testARowWithWordsTheSearchDoesNotKnowIsLeftOut() throws {
        let row = try found("title", in: "ScrollView { List { for i in range(0, 5) key i { Text(l10n(\"title\")) } } }", LoomTextFindProjection())
        XCTAssertEqual(row.matches, 0)
        XCTAssertEqual(row.asked, 0)

        let plain = try found("row 1", in: "ScrollView { List { for i in range(0, 5) key i { Text(\"row \\(i)\") } } }", LoomTextFindProjection())
        XCTAssertEqual(plain.matches, 1)
    }

    func testTranslationsKeepTheirArguments() {
        var calls: [(String, [Value])] = []
        let known = environment(LoomTextFindProjection(localize: { key, arguments in
            calls.append((key, arguments))
            return key == "known" ? "word" : nil
        }))
        XCTAssertEqual(known.localized("known"), "word")
        XCTAssertEqual(known.formatted("known", [.int(2), .string("x")]), "word")
        XCTAssertFalse(known.unsupported)
        XCTAssertEqual(known.localized("other"), "other")
        XCTAssertTrue(known.unsupported)
        XCTAssertEqual(calls.map(\.0), ["known", "known", "other"])
        XCTAssertEqual(calls.map(\.1), [[], [.int(2), .string("x")], []])

        let formatted = environment(LoomTextFindProjection(localize: { _, _ in nil }))
        XCTAssertNil(formatted.formatted("other", [.int(1)]))
        XCTAssertTrue(formatted.unsupported)
    }

    func testFunctionsOfTheAppAnswerOnlyThroughTheSearch() {
        var calls: [(String, [Value])] = []
        let projection = LoomTextFindProjection(evaluate: { name, arguments in
            calls.append((name, arguments))
            return name == "probe.label" ? .string("label \(arguments.map(\.text).joined())") : nil
        })
        let allowed = environment(projection, functions: ["probe.feed", "probe.label"])
        XCTAssertEqual(allowed.host(1, [.int(4)]), .string("label 4"))
        XCTAssertFalse(allowed.unsupported)
        XCTAssertEqual(allowed.host(0, []), .null)
        XCTAssertTrue(allowed.unsupported)
        XCTAssertEqual(calls.map(\.0), ["probe.label", "probe.feed"])
        XCTAssertEqual(calls.first?.1, [.int(4)])

        for index in [Int32(-1), 2, .max] {
            let unknown = environment(projection, functions: ["probe.feed", "probe.label"])
            XCTAssertEqual(unknown.host(index, []), .null)
            XCTAssertTrue(unknown.unsupported)
        }
        XCTAssertEqual(calls.count, 2)

        let denied = environment(LoomTextFindProjection(), functions: ["probe.label"])
        XCTAssertEqual(denied.host(0, [.int(4)]), .null)
        XCTAssertTrue(denied.unsupported)
    }

    func testPictureSizesAreNotAskedFor() {
        let pictures = environment(LoomTextFindProjection(localize: { key, _ in key }))
        XCTAssertNil(pictures.imageSize("photo"))
        XCTAssertTrue(pictures.unsupported)
    }

    func testDatesAndNumbersFollowTheScreen() {
        let live = Live()
        let screen = environment(LoomTextFindProjection(), live: live)
        XCTAssertEqual(screen.loomLocale, live.loomLocale)
        XCTAssertEqual(screen.loomTimeZone, live.loomTimeZone)

        let alone = environment(LoomTextFindProjection())
        XCTAssertEqual(alone.loomLocale, LoomEnvironmentDefaults.locale)
        XCTAssertEqual(alone.loomTimeZone, LoomEnvironmentDefaults.timeZone)
    }
}
