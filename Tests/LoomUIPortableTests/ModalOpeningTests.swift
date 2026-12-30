import XCTest
@testable import LoomUI

final class ModalOpeningTests: XCTestCase {
    private final class Menu {
        var current: String?
        var owner: String?
        var pending: Int?
        var asked: [String] = []

        func start(source: String? = nil, snapshot: Int? = nil, searches: Bool = true) -> ModalMorphStart<String, Int> {
            asked = []
            return ModalMorphStart(source: source, snapshot: snapshot, searches: searches, current: ask("current", current), owner: ask("owner", owner), pending: ask("pending", pending))
        }

        private func ask<Answer>(_ name: String, _ answer: Answer?) -> Answer? {
            asked.append(name)
            return answer
        }
    }

    func testAGivenSourceOrSnapshotLeavesTheMenuAlone() {
        let menu = Menu()
        (menu.current, menu.owner, menu.pending) = ("current", "owner", 2)
        let both = menu.start(source: "given", snapshot: 1)
        XCTAssertEqual(both.source, "given")
        XCTAssertNil(both.snapshot)
        XCTAssertEqual(menu.asked, [])
        let picture = menu.start(snapshot: 1)
        XCTAssertNil(picture.source)
        XCTAssertEqual(picture.snapshot, 1)
        XCTAssertEqual(menu.asked, [])
    }

    func testPreviewsAndPopoversDoNotTakeTheMenuSource() {
        let menu = Menu()
        (menu.current, menu.owner, menu.pending) = ("current", "owner", 2)
        let start = menu.start(searches: false)
        XCTAssertNil(start.source)
        XCTAssertNil(start.snapshot)
        XCTAssertEqual(menu.asked, [])
        XCTAssertEqual(menu.start(source: "given", searches: false).source, "given")
        XCTAssertEqual(menu.start(snapshot: 1, searches: false).snapshot, 1)
    }

    func testTheRunningActionComesBeforeTheOwnerAndTheOwnerBeforeThePicture() {
        let menu = Menu()
        (menu.current, menu.owner, menu.pending) = ("current", "owner", 2)
        XCTAssertEqual(menu.start().source, "current")
        XCTAssertEqual(menu.asked, ["current"])
        menu.current = nil
        let owned = menu.start()
        XCTAssertEqual(owned.source, "owner")
        XCTAssertNil(owned.snapshot)
        XCTAssertEqual(menu.asked, ["current", "owner"])
        menu.owner = nil
        let pictured = menu.start()
        XCTAssertNil(pictured.source)
        XCTAssertEqual(pictured.snapshot, 2)
        XCTAssertEqual(menu.asked, ["current", "owner", "pending"])
    }
}
