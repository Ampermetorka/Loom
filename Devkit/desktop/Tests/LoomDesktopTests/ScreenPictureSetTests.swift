#if LOOM_CAPTURE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class ScreenPictureSetTests: XCTestCase {

    func testRowsInFirstFrameUpdatesCannotUndoPictureWorkload() throws {
        let document = try LoomCompiler.compile("state rows = [[\"id\": 0, \"title\": \"Old\"]]\nText(\"Rows\")")
        var base = Scenario()
        base.update["rows"] = .list([.record(["id": .int(1), "title": .string("First")]), .record(["id": .int(2), "title": .string("Second")])])
        let variant = ScreenPictureSet.Variant(dark: false, wide: false, long: false, rtl: false)
        let values = variant.scenario(base, document: document)
        XCTAssertNil(values.update["rows"])
        for (name, count) in [("none", 0), ("one", 1), ("many", 20_000)] {
            let made = CheckData.state(name, document: document, mock: values.state)
            XCTAssertEqual(made.rows, count)
            XCTAssertEqual(made.state["rows"]?.asList?.count, count)
            if count > 0 { XCTAssertEqual(made.state["rows"]?.asList?.first?.fields?["title"]?.asString, "First") }
        }
        XCTAssertEqual(base.update["rows"]?.asList?.count, 2)
    }

    func testLongTextPreservesIDsLinksAndFormatArguments() throws {
        let document = try LoomCompiler.compile("state heading = \"Heading\"\nstate rows = [[\"id\": \"stable\", \"title\": \"Hi %@\", \"body\": \"https://example.com\"]]\nText(heading)")
        let variant = ScreenPictureSet.Variant(dark: true, wide: false, long: true, rtl: true)
        let values = variant.scenario(Scenario(), document: document)
        XCTAssertEqual(values.theme, "dark")
        XCTAssertTrue(values.rightToLeft)
        XCTAssertNotEqual(values.state["heading"]?.asString, "Heading")
        guard case let .list(rows)? = values.state["rows"], case let .record(row)? = rows.first,
              let title = row["title"]?.asString else { return XCTFail("missing row title") }
        XCTAssertEqual(row["id"]?.asString, "stable")
        XCTAssertEqual(row["body"]?.asString, "https://example.com")
        XCTAssertGreaterThan(title.count, "Hi %@".count)
        XCTAssertEqual(title.components(separatedBy: "%@").count, 2)
    }
}
#endif
