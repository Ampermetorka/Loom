import Foundation
@testable import LoomUI
import XCTest

final class OverrideStorageDecodersTests: XCTestCase {
    let date = Date(timeIntervalSince1970: 123.5)

    func testRecordDiffAndScreenID() throws {
        let record = LoomOverrideRecord(id: "home", base: nil, baseSource: "a", source: "b", request: "edit",
                                        diff: "+é", created: date, updated: date, state: .pending, redoRequested: date, attempts: 2)
        let data = try JSONSerialization.data(withJSONObject: record.json, options: [.sortedKeys])
        XCTAssertEqual(try LoomOverrideRecord(data: data, isValidScreenID: { $0 == "home" }), record)
        XCTAssertThrowsError(try LoomOverrideRecord(data: data, isValidScreenID: { _ in false }))
        var json = record.json
        json["diff"] = nil
        json["diffBase64"] = Data(record.diff.utf8).base64EncodedString()
        let encoded = try JSONSerialization.data(withJSONObject: json)
        XCTAssertEqual(try LoomOverrideRecord(data: encoded, isValidScreenID: { _ in true }), record)
        var padded = data
        padded.append(Data(repeating: 32, count: LoomOverrideRecord.maxBytes + 1 - data.count))
        XCTAssertThrowsError(try LoomOverrideRecord(data: padded, isValidScreenID: { _ in true }))
    }
}
