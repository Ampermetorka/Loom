import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollStackTests: XCTestCase {
    private final class View {
        let name: String

        init(_ name: String) { self.name = name }
    }

    private final class Document: LoomMediaStackHost {
        let stack = LoomMediaScrollStack()
        var stackedItems: [View] = []
        var overlayItem: View?
        private(set) var placements = 0

        var names: [String] { stackedItems.map(\.name) }

        func holds(_ item: View) -> Bool { stackedItems.contains { $0 === item } }

        func place(_ item: View, below ceiling: View?) {
            placements += 1
            let isNew = !holds(item)
            stackedItems.removeAll { $0 === item }
            let index = stackedItems.firstIndex { $0 === ceiling } ?? stackedItems.count
            stackedItems.insert(item, at: index)
            if isNew { stack.added(to: self) }
        }

        func add(_ item: View) { place(item, below: nil) }
        func add(media name: String) { stack.add(media: View(name), to: self) }
    }

    func testMediaIsAddedUnderTheOverlay() {
        let document = Document()
        document.add(media: "first")
        XCTAssertEqual(document.names, ["first"])

        let overlay = View("overlay")
        document.overlayItem = overlay
        document.add(media: "early")
        XCTAssertEqual(document.names, ["first", "early"])
        document.add(overlay)
        document.add(media: "second")
        XCTAssertEqual(document.names, ["first", "early", "second", "overlay"])
    }

    func testAViewAddedByOthersEndsUpUnderTheOverlay() {
        let document = Document()
        let overlay = View("overlay")
        document.overlayItem = overlay
        document.add(overlay)
        document.add(View("stranger"))
        XCTAssertEqual(document.names, ["stranger", "overlay"])
    }

    func testAnOverlayAddedLaterStaysOverTheOthers() {
        let document = Document()
        document.add(View("first"))
        let overlay = View("overlay")
        document.overlayItem = overlay
        document.add(overlay)
        XCTAssertEqual(document.names, ["first", "overlay"])
        document.add(View("stranger"))
        XCTAssertEqual(document.names, ["first", "stranger", "overlay"])
    }

    func testNothingMovesWithoutAnOverlay() {
        let document = Document()
        document.add(View("first"))
        document.add(View("stranger"))
        XCTAssertEqual(document.names, ["first", "stranger"])
        XCTAssertEqual(document.placements, 2)
    }

    func testAddingMediaPlacesItOnce() {
        let document = Document()
        let overlay = View("overlay")
        document.overlayItem = overlay
        document.add(overlay)
        let before = document.placements
        document.add(media: "media")
        XCTAssertEqual(document.placements, before + 1)
    }
}
