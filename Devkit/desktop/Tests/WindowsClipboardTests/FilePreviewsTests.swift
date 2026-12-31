#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices
import XCTest
@testable import WindowsClipboard

final class FilePreviewsTests: XCTestCase {
    func testAnUnknownFileIsShownInItsFolderAndAFolderIsClosed() throws {
        let previews = try XCTUnwrap(WindowsPlatform(FakeOwner()).filePreviews)
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("loom-preview-\(UUID().uuidString).loom_nonexistent_ext_999")
        try Data("unknown".utf8).write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let folder = FileManager.default.temporaryDirectory
        let refused = expectation(description: "refused"), closed = expectation(description: "closed")
        previews.show { nil }
        previews.show {
            XCTAssertTrue(Thread.isMainThread)
            return PlatformFilePreview(file: file, title: "Unknown\0", closed: { XCTFail() }, refused: { refused.fulfill() })
        }
        previews.show { PlatformFilePreview(file: folder, title: "Folder", closed: { closed.fulfill() }, refused: { XCTFail() }) }
        previews.hide()
        wait(for: [refused, closed], timeout: 5, enforceOrder: true)
    }
}
#endif
