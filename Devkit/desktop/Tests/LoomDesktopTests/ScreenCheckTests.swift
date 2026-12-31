#if LOOM_CAPTURE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class ScreenCheckTests: XCTestCase {
    func testGeneratedRowsHaveTheirOwnIdsAndAreTheSameEveryTime() throws {
        let document = try LoomCompiler.compile("state rows = [[\"id\": 1, \"title\": \"A long title\"]]\nText(\"x\")")
        let made = CheckData.state("many", document: document, mock: [:])
        XCTAssertEqual(made.state, CheckData.state("many", document: document, mock: [:]).state)
        guard case let .list(rows)? = made.state["rows"] else { return XCTFail("no rows") }
        let ids = rows.compactMap { row -> Value? in
            guard case let .record(fields) = row else { return nil }
            return fields["id"]
        }
        XCTAssertEqual(ids.count, 20_000)
        XCTAssertEqual(Set(ids.map(\.text)).count, 20_000)
    }

    func testUnknownNamesAndOptionsOfAWindowAreRefused() throws {
        XCTAssertThrowsError(try Options(["a.loom", "--data", "none"]))
    }
}
#endif
