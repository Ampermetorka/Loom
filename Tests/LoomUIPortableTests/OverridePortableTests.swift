import XCTest
@testable import LoomUI

final class OverridePortableTests: XCTestCase {
    func testRecordPersistsBaseAndPendingRequest() throws {
        let versioning = LoomOverrideVersioning(flavour: "test", build: "7", abi: "a", revision: { 42 }, screen: { $0 })
        let date = Date(timeIntervalSince1970: 100)
        let base = versioning.base(id: "chat")
        let record = LoomOverrideRecord(id: "chat", base: base, baseSource: "old", source: "new", request: "Wider",
                                        diff: "+width", created: date, updated: date, state: .pending, attempts: 2)
        let json = record.json
        XCTAssertEqual(LoomOverrideBase(json: json["base"]), base)
        XCTAssertEqual(json["state"] as? String, "pending")
        XCTAssertEqual(json["request"] as? String, "Wider")
        XCTAssertEqual(json["attempts"] as? Int, 2)
    }
}
