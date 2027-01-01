import Foundation
import HostInput
import PlatformLinux
import PlatformServices
import XCTest
@testable import LinuxPortal

final class FilesTests: XCTestCase {
    private var root = URL(fileURLWithPath: "/")
    private let red = #"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2" fill="red"/></svg>"#

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("files-" + UUID().uuidString)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: root)
    }

    private func write(_ text: String, to path: String) throws {
        let file = root.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: file)
    }

    func testFoldersFollowTheBaseDirectoryRules() {
        XCTAssertEqual(HostFiles.dataFolders([:], home: "/home/me"), ["/home/me/.local/share", "/usr/local/share", "/usr/share"])
        XCTAssertEqual(HostFiles.dataFolders(["XDG_DATA_HOME": "data", "XDG_DATA_DIRS": "/a:b:/c"], home: "/home/me"), ["/home/me/.local/share", "/a", "/c"])
    }

    func testDataHomeIsASinglePathEvenWhenItContainsAColon() {
        let environment = ["XDG_DATA_HOME": "/data/chat:work", "XDG_DATA_DIRS": "/a:/b"]
        XCTAssertEqual(HostFiles.dataFolders(environment), ["/data/chat:work", "/a", "/b"])
        XCTAssertEqual(HostFiles.dataFolders(["XDG_DATA_HOME": "relative:/other"], home: "/home/me").first, "/home/me/.local/share")
    }

    func testAnIconIsDrawnAtTheRequestedSize() throws {
        try write(red, to: "icon.svg")
        let picture = try XCTUnwrap(HostFiles.picture(at: root.path + "/icon.svg", pixels: 32))
        XCTAssertEqual([picture.image.width, picture.image.height], [32, 16])
        XCTAssertEqual(picture.image.pixels?.premultipliedRGBA.prefix(4), Data([255, 0, 0, 255]))
        XCTAssertNil(picture.uri)
        XCTAssertNil(picture.modificationTime)
        try write("not a picture", to: "icon.png")
        for (path, pixels) in [("/icon.png", 32), ("/missing.svg", 32), ("", 32), ("/icon.svg", 0), ("/icon.svg", 5000)] {
            XCTAssertNil(HostFiles.picture(at: root.path + path, pixels: pixels), path)
        }
    }

    func testTheSessionShowsAnIconAndAThumbnail() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_FILES_SMOKE"] == "1")
        XCTAssertTrue(LinuxPlatform.install())
        try write("report", to: "Отчёт #1.pdf")
        let file = root.appendingPathComponent("Отчёт #1.pdf")
        let workspace = Platform.current.workspace
        let icon = try XCTUnwrap(workspace.iconImage(forFile: file.path, pixelSize: CGSize(width: 32, height: 32)))
        XCTAssertEqual([icon.width, icon.height], [32, 32])
        let wake = HostMainQueue.wake
        defer { HostMainQueue.wake = wake }
        var wakes = 0
        HostMainQueue.wake = { wakes += 1 }
        for count in 1...2 {
            let answered = expectation(description: "thumbnail")
            workspace.thumbnail(for: file, size: CGSize(width: 64, height: 64), scale: 2) { image in
                XCTAssertTrue(Thread.isMainThread)
                XCTAssertEqual(image.map { [$0.width, $0.height] }, [128, 90])
                XCTAssertEqual(image?.pixels?.premultipliedRGBA.prefix(4), Data([10, 20, 30, 255]))
                answered.fulfill()
            }
            wait(for: [answered], timeout: 5)
            XCTAssertEqual(wakes, count)
        }
        let previews = try XCTUnwrap(Platform.current.filePreviews)
        let closed = ["first", "second"].map { expectation(description: $0) }
        for closed in closed {
            previews.show { PlatformFilePreview(file: file, title: "Report", closed: { closed.fulfill() }) }
        }
        wait(for: closed, timeout: 5, enforceOrder: true)
    }
}
