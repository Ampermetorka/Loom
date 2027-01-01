import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ControlYieldTests: LoomUITestCase {
    func testDocumentsWithoutTakesFocusPayNothing() throws {
        let view = try hostedView("Rect().frame(width: 400, height: 300).onDrag { }.yieldsToControls(false)")
        XCTAssertFalse(view.runtime.declinesFocus)
        XCTAssertFalse(view.pointerDeclinesFocus(at: CGPoint(x: 20, y: 250)))
    }
}
