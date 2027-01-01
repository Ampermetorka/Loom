import AppKit
import LoomCompiler
import LoomCore
import XCTest
@testable import LoomUI

final class ReplacedDocumentLoadMoreTests: XCTestCase {
    func testReplacementDocumentLoadsItsOwnPages() throws {
        func page(_ title: String) throws -> Document {
            try LoomCompiler.compile("""
            state loads = 0
            ScrollView {
                Text("\(title)")
            }.frame(height: 120).loadMore()
            on loadMore(id) { loads = loads + 1 }
            """)
        }
        let frame = NSRect(x: 0, y: 0, width: 300, height: 240)
        let window = makeWindow(frame: frame, deferred: true)
        defer { window.close() }
        let view = openPage(document: try page("First screen"), frame: frame)
        window.contentView = view
        view.updateNow()
        XCTAssertEqual(view.runtime.value(of: "loads"), .int(1))

        view.update(context: LoomUIContext(theme: .light, localize: { $0 }), document: try page("Second screen"))
        view.updateNow()
        XCTAssertEqual(view.runtime.value(of: "loads"), .int(2))
    }
}
