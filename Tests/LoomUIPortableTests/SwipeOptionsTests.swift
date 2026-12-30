import LoomCore
import XCTest

final class SwipeOptionsTests: XCTestCase {
    private func record(_ fields: [String: Value]) -> LoomRecord { LoomRecord(fields) }
    private func option(_ id: String, _ fields: [String: Value] = [:]) -> Value { .record(record(fields.merging(["id": .string(id)]) { $1 })) }

    func testAnOptionFillsWhatTheDocumentLeavesOut() throws {
        let plain = try XCTUnwrap(LoomSwipeOptionFields(option("pin")))
        XCTAssertEqual([plain.title, plain.icon, plain.group], ["pin", "", "pin"])
        XCTAssertEqual([plain.destructive, plain.fill, plain.closeOnUpdate], [false, false, false])
        XCTAssertNil(plain.color)
        let full = try XCTUnwrap(LoomSwipeOptionFields(option("delete", [
            "title": "Delete", "icon": "trash", "color": "#ff0000ff", "iconColor": "white", "textColor": "red", "destructive": .bool(true),
            "fill": .bool(true), "closeOnUpdate": .bool(true), "animationGroup": "remove",
        ])))
        XCTAssertEqual([full.title, full.icon, full.group], ["Delete", "trash", "remove"])
        XCTAssertEqual([full.color, full.iconColor, full.textColor], [.rgba(0xff00_00ff), .token("white"), .token("red")])
        XCTAssertEqual([full.destructive, full.fill, full.closeOnUpdate], [true, true, true])
        XCTAssertNotEqual(plain, full)
    }

    func testOnlyRecordsAreOptions() {
        XCTAssertEqual(LoomSwipeOptionFields.list(.list([option("a"), .string("b"), .null, option("c")])).map(\.id), ["a", "c"])
        XCTAssertEqual(LoomSwipeOptionFields.list(option("a")), [])
        XCTAssertEqual(LoomSwipeOptionFields.list(nil), [])
    }

    func testEachDirectionShowsItsSideFromTheEdgeInwards() {
        let lists = LoomSwipeOptionLists(record(["leading": .list([option("pin"), option("read")]), "trailing": .list([option("archive"), option("delete")])]))
        func ids(_ direction: CGFloat, _ rightToLeft: Bool) -> [String] { lists.options(direction: direction, rightToLeft: rightToLeft).map(\.id) }
        XCTAssertEqual(ids(1, false), ["pin", "read"])
        XCTAssertEqual(ids(-1, false), ["archive", "delete"])
        XCTAssertEqual(ids(1, true), ["delete", "archive"])
        XCTAssertEqual(ids(-1, true), ["read", "pin"])
    }

    func testListsChangeWithTheirOptions() {
        let one = record(["leading": .list([option("pin")])])
        XCTAssertEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["leading": .list([option("pin")]), "edge": 20])))
        XCTAssertNotEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["trailing": .list([option("pin")])])))
        XCTAssertNotEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["leading": .list([option("pin", ["title": "Pin"])])])))
    }

    func testAnEdgeZoneClaimsBothEndsOfTheRow() {
        let fields = record(["edge": 20])
        func claims(_ x: CGFloat) -> Bool { LoomSwipeOptionLists.edgeClaims(fields) { (x, 100) } }
        XCTAssertEqual([0, 20, 20.5, 79.5, 80, 100].map(claims), [true, true, false, false, true, true])
        for open in [record([:]), record(["edge": 0]), record(["edge": -5])] {
            XCTAssertTrue(LoomSwipeOptionLists.edgeClaims(open) {
                XCTFail("without a zone the row is not measured")
                return (50, 100)
            })
        }
    }

    func testThePageReportKeepsAllFourFields() throws {
        for (progress, translation, velocity) in [(0.25, 50.0, 300.0), (-0.25, -50, -300), (1, 500, 0), (-1, -500, 0), (0, 50, 0)] {
            let fields: [Value] = ["changed", .double(progress), .double(translation), .double(velocity)]
            let call = try XCTUnwrap(LoomRustSwipe.Call(.list([1, 2, .list(fields)])))
            guard case let .record(r) = call.argument else { return XCTFail("missing report") }
            XCTAssertEqual([r["phase"], r["progress"], r["translation"], r["velocity"]], fields.map(Optional.some))
        }
    }
}
