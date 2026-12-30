#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class ScenarioExpectationTests: XCTestCase {
    func testScenarioExpectEvaluatesExpressionsAgainstTheRenderedScreen() throws {
        let folder = try makeFolder()
        let mock = #"""
        {
          "scenarios": {
            "matching": {"actions": [
              {"set": {"title": "Updated"}},
              {"expect": "element(\"title\").text == \"Updated\" && state(\"title\") == \"Updated\""},
              {"expect": true}
            ]},
            "mismatch": {"actions": [
              {"expect": "element(\"title\").text == \"Missing\""}
            ]},
            "boolean-failure": {"actions": [{"expect": false}]}
          }
        }
        """#
        try mock.write(to: folder.appendingPathComponent("status.mock.json"), atomically: true, encoding: .utf8)
        let file = folder.appendingPathComponent("status.loom")
        let tools = LoomDeveloperTools()
        let matching = try tools.tree(file, scenario: "matching")
        XCTAssertEqual(matching.first(where: { $0["id"] as? String == "title" })?["text"] as? String, "Updated")
        XCTAssertThrowsError(try tools.tree(file, scenario: "mismatch")) {
            XCTAssertTrue(String(describing: $0).contains(#"element("title").text is "Ready", expected "Missing""#))
        }
        XCTAssertThrowsError(try tools.tree(file, scenario: "boolean-failure")) {
            XCTAssertTrue(String(describing: $0).contains("expectation failed"))
        }
    }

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
