#if canImport(AppKit)
import Foundation
import LoomCore
import LoomTools
import XCTest

final class FixtureLibraryIsolationTests: XCTestCase {
    func testBatchUsesEachScreensCompanionManifest() throws {
        let folder = try temporaryFolder()
        try writeFixture("badge", method: "unread", label: "Unread", in: folder)
        try writeFixture("chats", method: "list", label: "Chats", in: folder)

        let tools = LoomDeveloperTools()
        for name in ["badge", "chats"] {
            let single = try tools.test(folder.appendingPathComponent("\(name).loom"))
            XCTAssertEqual(single.failed, 0, single.summary)
            XCTAssertEqual(single.passed, 1, single.summary)
        }
        let batch = try tools.test(folder)
        XCTAssertEqual(batch.passed, 2, batch.summary)
        XCTAssertEqual(batch.failed, 0, batch.summary)

        let library = try LoomLibraryManifest.load(folder.appendingPathComponent("chats.libraries.json"))
        let explicit = try LoomDeveloperTools(libraries: [library]).test(folder.appendingPathComponent("badge.loom"))
        XCTAssertEqual(explicit.failed, 1, explicit.summary)
        XCTAssertTrue(explicit.summary.contains("unknown function fixture.unread"), explicit.summary)

        let registry = LoomLibraries()
        let profile = LoomHostProfile(name: "Fixture", prelude: { nil }, libraries: { registry })
        XCTAssertEqual(try LoomDeveloperTools(profile: profile).test(folder).passed, 2)
        XCTAssertNil(registry.libraries["fixture"])
    }

    func testCheckUsesEachScreensCompanionManifest() throws {
        let folder = try temporaryFolder()
        try writeFixture("badge", method: "unread", label: "Unread", in: folder)
        try writeFixture("chats", method: "list", label: "Chats", in: folder)

        let checked = LoomDeveloperCommand(currentDirectory: folder).run(["check", "."])
        XCTAssertTrue(checked.ok, checked.message)
        XCTAssertEqual(checked.payload["checked"] as? Int, 6, checked.message)
    }

    func testALibraryManifestKeepsItsBinding() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("loom-binding-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: file) }
        let library = LoomLibrary(name: "bound", summary: "A bound library", binding: "Feature.Session", functions: [])
        try LoomLibraryManifest.data(library).write(to: file)
        XCTAssertEqual(try LoomLibraryManifest.load(file), library)
    }

    private func writeFixture(_ screen: String, method: String, label: String, in folder: URL) throws {
        let name = "fixture.\(method)"
        let library = LoomLibrary(name: "fixture", summary: "Fixture sources", functions: [
            LoomFunction(name, kind: .source, summary: "Loads the test label"),
        ])
        try LoomLibraryManifest.data(library).write(to: folder.appendingPathComponent("\(screen).libraries.json"))
        try """
        import fixture
        state label = "Loading" from \(name)()
        Text(label).id("label")
        """.write(to: folder.appendingPathComponent("\(screen).loom"), atomically: true, encoding: .utf8)
        try """
        test "renders \(label)" {
            expect(element("label").text == "\(label)")
            expectCall("\(name)")
        }
        """.write(to: folder.appendingPathComponent("\(screen).test.loom"), atomically: true, encoding: .utf8)
        let mock = try JSONSerialization.data(withJSONObject: ["libraries": [name: ["value": label]]])
        try mock.write(to: folder.appendingPathComponent("\(screen).mock.json"))
    }
}
#endif
