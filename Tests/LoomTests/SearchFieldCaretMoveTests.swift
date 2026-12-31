import Foundation
import LoomCore
import XCTest

final class SearchFieldCaretMoveTests: XCTestCase {
    func testOnlyAnExtendingMoveRequestsANeighborOfANonemptySelection() {
        let selection = NSRange(location: 2, length: 4)
        let collapsed = LoomSearchFieldCaretMove(from: selection, anchor: 6, forward: false, extending: false) { _ in
            XCTFail("collapsing uses the existing edge")
            return nil
        }
        XCTAssertEqual(collapsed.selection, NSRange(location: 2, length: 0))
        var seen: [Int] = []
        let extended = LoomSearchFieldCaretMove(from: selection, anchor: 6, forward: false, extending: true) { seen.append($0); return 0 }
        XCTAssertEqual(seen, [2])
        XCTAssertEqual(extended.selection, NSRange(location: 0, length: 6))
        XCTAssertEqual(extended.anchor, 6)
        XCTAssertEqual(extended.head, 0)
    }
}
