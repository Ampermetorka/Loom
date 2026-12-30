#if os(Linux) || os(Windows)
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer
#if os(Windows)
import WinSDK
#endif

final class ZoneDataTests: XCTestCase {
    private var root = URL(fileURLWithPath: "")

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root.appendingPathComponent("zoneinfo"), withIntermediateDirectories: true)
    }

    override func tearDown() { try? FileManager.default.removeItem(at: root) }

    func testAFolderCountsOnlyWithAllFourFiles() throws {
        let program = root.appendingPathComponent("LoomDesktop")
        for file in ZoneData.files {
            XCTAssertNil(ZoneData.folder(for: program))
            try Data([0]).write(to: root.appendingPathComponent("zoneinfo/" + file))
        }
        XCTAssertEqual(ZoneData.folder(for: program)?.path, root.appendingPathComponent("zoneinfo").path)
    }

    func testTheFilesAreNewerThanFoundation() throws {
        try XCTSkipIf(ProcessInfo.processInfo.environment.keys.contains(where: ZoneData.names), "the user has set newer data")
        XCTAssertLessThan(TimeZone.timeZoneDataVersion, "2026f")
        ZoneData.install()
        XCTAssertFalse(ProcessInfo.processInfo.environment.keys.contains(where: ZoneData.names))
    }

    func testAFolderThatICUCannotReadIsNotUsed() throws {
        try XCTSkipIf(ProcessInfo.processInfo.environment.keys.contains(where: ZoneData.names), "the user has set newer data")
        #if os(Windows)
        let names = ["a;b", String(repeating: "d", count: 244 - root.path.count)]
        #else
        let names = ["a:b"]
        #endif
        XCTAssertTrue(try icuFinds("zoneinfo"))
        for name in names { XCTAssertFalse(try icuFinds(name), name) }
        XCTAssertFalse(ZoneData.icuFindsFolder)
    }

    private func icuFinds(_ name: String) throws -> Bool {
        let folder = root.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for file in ZoneData.files { try Data([0]).write(to: folder.appendingPathComponent(file)) }
        #if os(Windows)
        let variable = Array(ZoneData.variable.utf16) + [0]
        XCTAssertTrue(SetEnvironmentVariableW(variable, Array(folder.path.utf16) + [0]))
        defer { XCTAssertTrue(SetEnvironmentVariableW(variable, nil)) }
        #else
        ZoneData.set(folder.path)
        defer { ZoneData.set(nil) }
        #endif
        return ZoneData.icuFindsFolder
    }

    #if DEBUG
    func testTheProgramUsesTheFilesUnlessTheUserNamesAFolder() throws {
        let folder = try XCTUnwrap(ZoneData.bundledFolder(environment: [:]))
        XCTAssertEqual(folder.lastPathComponent, "zoneinfo")
        XCTAssertNil(ZoneData.bundledFolder(environment: [ZoneData.variable: root.path]))
    }
    #endif
}
#endif
