import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class RevealMenuPolicyTests: XCTestCase {
    func testMenuVisibilityAndLabels() {
        typealias Policy = LoomMenuVisibilityPolicy
        let items: [(Bool, String?)?] = [nil, (true, nil), (false, "edit")]
        XCTAssertFalse(Policy.isShown(items, excluding: ["edit"]) { $0 })
        XCTAssertTrue(Policy.isShown(items, excluding: []) { $0 })
        let screen = CGRect(x: 0, y: 0, width: 50, height: 60)
        XCTAssertEqual(Policy.visibleBounds(betterInside: false, isFullScreen: true, ownerFrame: .zero, screenVisibleFrame: screen), .zero)
        let title = String(repeating: "é", count: 30)
        XCTAssertEqual(Policy.title(title + "!", removeTail: true), title + "…")
        XCTAssertEqual(Policy.title(title + "!", removeTail: false), title + "!")
        XCTAssertFalse(Policy.equal(title, true, to: title, false))
        XCTAssertEqual(LoomContextMenuKeyEquivalent.cmdc.rawValue, "⌘C")
    }
}
