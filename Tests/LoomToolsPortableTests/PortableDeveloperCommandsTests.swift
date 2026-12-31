import Foundation
import LoomCompiler
import LoomCore
@testable import LoomTools
import LoomUI
import XCTest

final class PortableDeveloperCommandsTests: XCTestCase {
    func testGraphPagesKeepScreenOrderAcrossFailuresAndLimits() throws {
        let screens = (100..<240).map { "screen\($0)" }
        let sources = Dictionary(uniqueKeysWithValues: screens.enumerated().map { index, id in
            (id, index % 7 == 0 ? "VStack { Text( }" : index % 3 == 0 ? "component Tag(label) { Text(label) }\nTag(label: \"a\")" : "Text(\"b\")")
        })
        for limit in [1, 5, 200] {
            var offset = 0, matches = [String](), failures = 0
            repeat {
                let page = try LoomProjectGraph.slice("Tag", screens: screens.shuffled(), contracts: [], offset: offset, limit: limit, batch: 90) { id in
                    try LoomCompiler.compile(sources[id] ?? "")
                }
                let users = try XCTUnwrap(page["users"] as? [[String: Any]])
                XCTAssertLessThanOrEqual(users.count, limit)
                matches += users.compactMap { $0["screen"] as? String }
                failures += page["errors"] as? Int ?? 0
                let scanned = try XCTUnwrap(page["scanned"] as? Int)
                guard (1...90).contains(scanned) else { return XCTFail("invalid page size") }
                offset += scanned
                XCTAssertEqual(page["next"] as? Int, offset < screens.count ? offset : nil)
            } while offset < screens.count
            XCTAssertEqual(offset, screens.count)
            XCTAssertEqual(failures, 20)
            XCTAssertEqual(matches, screens.indices.filter { $0 % 7 != 0 && $0 % 3 == 0 }.map { screens[$0] })
        }
        XCTAssertThrowsError(try LoomProjectGraph.slice("Tag", screens: screens, contracts: [], offset: -1, limit: 1, batch: 1) { _ in throw LoomToolError("unused") })
        let past = try LoomProjectGraph.slice("Tag", screens: screens, contracts: [], offset: 500, limit: 1, batch: 1) { _ in throw LoomToolError("unused") }
        XCTAssertEqual(past["scanned"] as? Int, 0)
    }

    func testGraphSortsForwardPagesAndMatchesEquivalentFunctionNames() throws {
        var document = try LoomCompiler.compile("state z = 0\nstate a = 0\non last() { z = 1 }\non first() { a = 1 }\nText(\"Tea\")")
        document.functions = ["shop.tea", "shop.café"]
        func page(_ query: String, _ offset: Int) throws -> [String: Any] {
            try LoomProjectGraph.slice(query, screens: ["menu"], contracts: [], offset: offset, limit: 1, batch: 1) { _ in document }
        }
        let first = try page("menu", 0)
        XCTAssertEqual(first["handlers"] as? [String], ["first"])
        XCTAssertEqual(first["state"] as? [String], ["a"])
        XCTAssertEqual(first["functions"] as? [String], ["shop.café"])
        XCTAssertEqual(first["next"] as? Int, 1)
        let last = try page("menu", 1)
        XCTAssertEqual(last["functions"] as? [String], ["shop.tea"])
        XCTAssertNil(last["next"])
        let users = try XCTUnwrap(page("shop.cafe\u{301}", 0)["users"] as? [[String: Any]])
        XCTAssertEqual(users.first?["edges"] as? [String], ["functions"])
    }

    func testStringSearchKeepsRankLengthAndKeyOrder() {
        let table = ["CHAT": "root", "chat.b": "second", "chat.a": "first",
                     "zchat": "inside", "a": "Chat", "b": "CHAT", "x": "none"]
        let keys = ["CHAT", "chat.a", "chat.b", "zchat", "a", "b"]
        let values = ["root", "first", "second", "inside", "Chat", "CHAT"]
        for limit in [Int.min, -1, 0, 1, 2, 3, 4, 5, 6, 7, Int.max] {
            let hits = LoomPortableFind.matchingStrings("cHaT", in: table, limit: limit)
            XCTAssertEqual(hits.map(\.key), Array(keys.prefix(max(0, limit))))
            XCTAssertEqual(hits.map(\.value), Array(values.prefix(max(0, limit))))
        }
        XCTAssertTrue(LoomPortableFind.matchingStrings(" ... ", in: table).isEmpty)
    }

    func testStringSearchKeepsUnicodeAndSplitWordMatches() {
        let table = ["É.chat": "first", "x.chat.e\u{301}": "second", "a": "é chat", "é": "Chat", "chat": "missing"]
        let hits = LoomPortableFind.matchingStrings("e\u{301}.CHAT", in: table, limit: 4)
        XCTAssertEqual(hits.map(\.key), ["É.chat", "x.chat.e\u{301}", "a", "é"])
        XCTAssertEqual(hits.map(\.value), ["first", "second", "é chat", "Chat"])
        XCTAssertEqual(LoomPortableFind.matchingStrings("É.Chat", in: table, limit: 2).map(\.key), ["É.chat", "x.chat.e\u{301}"])
    }

    func testALongDiffOfWindowsSourcesIsCutAtTheLineLimit() {
        let old = (1 ... 200).map { "Text(\"\($0)\")\r\n" }.joined()
        let new = old.replacingOccurrences(of: "Text", with: "Label")
        let diff = LoomPortableAST.shortDiff(from: old, to: new, name: "screen")
        XCTAssertTrue(diff.hasSuffix("more diff lines"), String(diff.suffix(80)))
        XCTAssertEqual(diff.utf8.filter { $0 == 10 }.count, LoomPortableAST.maxDiffLines)
    }
}
