import AppKit
import XCTest
@testable import LoomUI

final class ModalPresentationTests: XCTestCase {
    func testOwnerFilterAndClear() {
        let previous = LoomModalMorphContext.acceptsOwner
        defer { LoomModalMorphContext.acceptsOwner = previous }
        let w = makeWindow(frame: NSRect(x: 100, y: 100, width: 500, height: 400))
        let owner = NSView(frame: NSRect(x: 0, y: 0, width: 40, height: 40))
        w.contentView!.addSubview(owner)
        LoomModalMorphContext.acceptsOwner = { _ in false }
        LoomModalMorphContext.registerOwner(owner)
        XCTAssertNil(LoomModalMorphContext.consumeOwner())
        LoomModalMorphContext.acceptsOwner = { _ in true }
        LoomModalMorphContext.registerOwner(owner)
        LoomModalMorphContext.clearOwner(owner)
        XCTAssertNil(LoomModalMorphContext.consumeOwner())
        w.close()
    }

    func testWithSourceNestsAndRestores() {
        let outer = NSView(), inner = NSView()
        LoomModalMorphContext.withSource({ outer }) {
            XCTAssertTrue(LoomModalMorphContext.current?() === outer)
            LoomModalMorphContext.withSource({ inner }) {
                XCTAssertTrue(LoomModalMorphContext.current?() === inner)
            }
            XCTAssertTrue(LoomModalMorphContext.current?() === outer)
        }
        XCTAssertNil(LoomModalMorphContext.current)
    }
}
