#if canImport(AppKit)
import Foundation
import LoomTools
import XCTest

final class CommandComponentScaffoldTests: XCTestCase {
    func testComponentScaffoldsCompileAndRunTheirGeneratedFixtures() throws {
        let folder = try temporaryFolder()
        let command = LoomDeveloperCommand(currentDirectory: folder)

        for (name, symbol) in [("text", "TextComponent"), ("v-stack", "VStackComponent"), ("status-label", "StatusLabel")] {
            let created = command.run(["new", "component", name])
            XCTAssertTrue(created.ok, created.message)
            let files = try XCTUnwrap(created.payload["files"] as? [String])
            XCTAssertEqual(files.map { URL(fileURLWithPath: $0).lastPathComponent },
                           ["\(name).loom", "\(name).test.loom", "\(name).mock.json"])

            let source = try String(contentsOf: folder.appendingPathComponent("\(name).loom"), encoding: .utf8)
            XCTAssertTrue(source.contains("component \(symbol)(label)"), source)
            let checked = command.run(["check", "\(name).loom"])
            XCTAssertTrue(checked.ok, checked.message)
            let tested = try LoomDeveloperTools().test(folder.appendingPathComponent("\(name).loom"))
            XCTAssertEqual(tested.failed, 0, tested.summary)
            XCTAssertEqual(tested.passed, 1, tested.summary)
        }
    }
}
#endif
