@testable import LoomUI
import LoomNavigation
import XCTest

final class ModalSourceHoldTests: XCTestCase {
    func testRestoresOpacityWithoutRetainingTheSource() {
        var source: LoomHostView? = LoomHostView(frame: .zero)
        weak var removed = source
        source?.alphaValue = 0.7
        source?.isHidden = true
        let restore = source.map(LoomDocumentModal.hideSource)
        XCTAssertEqual(source?.alphaValue, 0)
        restore?()
        XCTAssertEqual(source?.alphaValue, 0.7)
        XCTAssertEqual(source?.isHidden, true)
        let again = source.map(LoomDocumentModal.hideSource)
        source = nil
        XCTAssertNil(removed)
        again?()
    }
}
