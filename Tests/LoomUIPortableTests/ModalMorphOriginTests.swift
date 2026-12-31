@testable import LoomUI
import XCTest

final class ModalMorphOriginTests: XCTestCase {
    func testOnlyAHeldSourceMayBeHiddenAndNeitherMayCrossWindows() throws {
        let window = modalTestWindow(), root = try XCTUnwrap(window.contentView)
        let view = LoomPlatformView(frame: CGRect(x: 10, y: 5, width: 20, height: 12))
        func offered(_ held: Bool = false, _ rect: CGRect? = nil) -> Bool {
            LoomDocumentModal.offersMorph(view, rect ?? view.bounds, in: window, held: held)
        }
        func unavailable() -> CGRect {
            XCTFail("Only a candidate in this window should be measured")
            return .zero
        }
        XCTAssertFalse(LoomDocumentModal.offersMorph(view, unavailable(), in: window))
        root.addSubview(view)
        XCTAssertTrue(offered())
        XCTAssertFalse(offered(false, .zero))
        root.isHidden = true
        XCTAssertFalse(LoomDocumentModal.offersMorph(view, unavailable(), in: window))
        root.isHidden = false
        view.isHidden = true
        XCTAssertFalse(offered())
        XCTAssertTrue(offered(true))
        view.frame.size.width = 0.5
        XCTAssertFalse(offered(true))
        view.frame.size.width = 80
        let other = modalTestWindow()
        try XCTUnwrap(other.contentView).addSubview(view)
        XCTAssertTrue(view.window === other)
        XCTAssertFalse(offered(true))
    }
}
