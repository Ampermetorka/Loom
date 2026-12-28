import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class PageMeasurementTests: XCTestCase {
    func testFirstLocalizedMeasurementUsesPageFormatting() throws {
        let document = try LoomCompiler.compile(#"Text(l10n("welcome", "Sam")).id("title")"#)
        let environment = DefaultEnvironment(strings: ["welcome": "Hello %@"])
        let text = TextSystem(theme: .light)
        var title: String?
        let size = text.inspectLayout(document: document, state: [:], environment: environment, trust: .app, maxWidth: 180) { id, _, _, label, _ in
            if id == "title" { title = label }
        }
        XCTAssertEqual(title, "Hello Sam")
        XCTAssertGreaterThan(try XCTUnwrap(size).height, 0)
    }

    func testWorkerCannotMeasureALivePageOrBorrowItsLastSize() throws {
        let document = try LoomCompiler.compile(#"Rect().fillWidth().height(43)"#)
        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: document, trust: .app))
        let layout = LoomHostLayout(measurer: TextSystem(theme: .light)), limit = CGSize(width: 90, height: 70)
        let size = layout.proposedSize(runtime, limit)
        XCTAssertEqual(size, CGSize(width: 90, height: 43))
        let done = expectation(description: "isolated measurement")
        Thread.detachNewThread {
            XCTAssertEqual(layout.proposedSize(runtime, limit), .zero)
            let isolated = LoomRuntime(document: document, trust: .app)
            XCTAssertEqual(LoomHostLayout(measurer: TextSystem(theme: .light)).proposedSize(isolated, limit), size)
            done.fulfill()
        }
        wait(for: [done], timeout: 5)
        XCTAssertEqual(layout.proposedSize(runtime, limit), size)
    }
}
