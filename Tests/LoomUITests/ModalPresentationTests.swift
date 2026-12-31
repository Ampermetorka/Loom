import AppKit
import XCTest
@testable import LoomUI

final class ModalPresentationTests: XCTestCase {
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
