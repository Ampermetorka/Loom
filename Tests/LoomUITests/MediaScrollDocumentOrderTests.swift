import AppKit
import XCTest
@testable import LoomUI

final class MediaScrollDocumentOrderTests: XCTestCase {
    private func assertStack(_ document: LoomMediaScrollContainer.Document, overlay: NSView, media: [NSView], file: StaticString = #filePath, line: UInt = #line) {
        let views = document.subviews
        guard let o = views.firstIndex(of: overlay) else {
            return XCTFail("the overlay stays in the document", file: file, line: line)
        }
        XCTAssertEqual(o, views.count - 1, "the overlay is on top", file: file, line: line)
        for view in media {
            let index = views.firstIndex(of: view)
            XCTAssertNotNil(index, file: file, line: line)
            XCTAssertLessThan(index ?? .max, o, "media stays under the overlay", file: file, line: line)
        }
    }

    func testMediaAddedThroughAddMediaKeepsTheOverlayOrder() {
        let document = LoomMediaScrollContainer.Document(frame: NSRect(x: 0, y: 0, width: 100, height: 400))
        let overlay = NSView()
        document.overlay = overlay
        document.addSubview(overlay)

        var media: [NSView] = []
        for _ in 0..<24 {
            let view = NSView()
            document.addMedia(view)
            media.append(view)
            assertStack(document, overlay: overlay, media: media)
        }
        media[3].removeFromSuperview()
        media.remove(at: 3)
        let view = NSView()
        document.addMedia(view)
        media.append(view)
        assertStack(document, overlay: overlay, media: media)
    }

    func testAnOverlayInstalledAfterMediaStaysOverIt() {
        let document = LoomMediaScrollContainer.Document(frame: NSRect(x: 0, y: 0, width: 100, height: 400))
        let first = NSView()
        document.addMedia(first)

        let overlay = NSView()
        document.overlay = overlay
        document.addSubview(overlay)
        assertStack(document, overlay: overlay, media: [first])

        let second = NSView()
        document.addMedia(second)
        assertStack(document, overlay: overlay, media: [first, second])
    }
}
