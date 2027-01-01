import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ViewAppearanceTests: XCTestCase {
    func testAppearanceHandlersRunOncePerView() throws {
        let plain = try LoomCompiler.compile("state rows = []\nVStack { for r in rows key r { Text(\"\\(r)\") } }")
        for _ in 0..<3 {
            let view = openPage(document: plain, frame: NSRect(x: 0, y: 0, width: 200, height: 200))
            view.updateNow()
        }

        let watched = try LoomCompiler.compile("state log = []\nVStack { Text(\"a\").onAppear { log = log + [\"in\"] }.id(\"a\") }")
        for _ in 0..<2 {
            let view = openPage(document: watched, frame: NSRect(x: 0, y: 0, width: 200, height: 200))
            view.updateNow()
            XCTAssertEqual((view.runtime.value(of: "log")?.asList ?? []).map { $0.text }, ["in"])
        }
    }
}
