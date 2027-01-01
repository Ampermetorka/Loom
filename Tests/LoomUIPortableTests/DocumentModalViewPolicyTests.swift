import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class DocumentModalViewPolicyTests: XCTestCase {
    func testAnAnchorFindsItsChildrenAndASourceIsHandedOn() {
        let parent = LoomPlatformView(frame: CGRect(x: 0, y: 0, width: 100, height: 100))
        parent.addSubview(LoomPlatformView(frame: CGRect(x: 0, y: 0, width: 20, height: 20)))
        let anchor = InteractionContentAnchor(host: parent)
        XCTAssertFalse(anchor.isAttached)
        XCTAssertNotNil(anchor.child(0))
        XCTAssertNil(anchor.child(9))
        let region = LoomDocumentModal.Region(host: parent, rect: CGRect(x: 1, y: 2, width: 10, height: 10))
        XCTAssertTrue(region.view === parent)
        LoomModalMorphContext.withSource({ parent }) {
            XCTAssertTrue(LoomModalMorphContext.current?() === parent)
        }

        let control = LoomHostedControl(LoomPlatformView(frame: CGRect(x: 0, y: 0, width: 20, height: 20)))
        let wrapped = LoomNativeContainer.wrapping(control)
        XCTAssertTrue(wrapped.control === control)
        XCTAssertTrue(wrapped.mountHost.appKitView === wrapped.view)
        XCTAssertEqual(wrapped.frame(for: CGRect(x: 2, y: 3, width: 40, height: 50)), CGRect(x: 2, y: 3, width: 40, height: 50))
    }
}
