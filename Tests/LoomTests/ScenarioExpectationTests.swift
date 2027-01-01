#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class ScenarioExpectationTests: XCTestCase {
    func testCheckRejectsTokensAfterAScenarioExpectation() throws {
        let folder = try makeFolder()
        try #"{"actions": [{"expect": "true false"}]}"#.write(
            to: folder.appendingPathComponent("status.mock.json"), atomically: true, encoding: .utf8
        )
        let result = LoomDeveloperCommand(currentDirectory: folder).run(["check", "status.loom"])
        XCTAssertFalse(result.ok, result.message)
        XCTAssertTrue(result.message.contains("unexpected token after test expression"), result.message)
    }

    func testATapWithOneCoordinateFails() throws {
        let folder = try makeFolder()
        try #"test "half a point" { tap("title", x: 3) }"#.write(
            to: folder.appendingPathComponent("status.test.loom"), atomically: true, encoding: .utf8
        )
        try #"Text("Ready").onTap { emit("tapped") }.id("title")"#.write(
            to: folder.appendingPathComponent("status.loom"), atomically: true, encoding: .utf8
        )
        let result = try LoomDeveloperTools().test(folder.appendingPathComponent("status.loom"))
        XCTAssertEqual(result.failed, 1, result.summary)
        XCTAssertTrue(result.summary.contains("x and y together"), result.summary)
    }

    private func makeFolder() throws -> URL {
        let folder = try temporaryFolder()
        try #"state title = "Ready"; Text(title).id("title")"#.write(
            to: folder.appendingPathComponent("status.loom"), atomically: true, encoding: .utf8
        )
        return folder
    }
}
#endif
