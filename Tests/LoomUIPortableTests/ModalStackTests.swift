import LoomCore
import XCTest
@testable import LoomUI

final class ModalStackTests: XCTestCase {
    private final class Sheet {}

    func testAnOverlaySkipsSubviewLookup() {
        let anchor = modalInsertionAnchor(
            isOverlay: true, subviews: { XCTFail(); return [1] },
            isOverlayRoot: { _ in true }, floatsAbove: { _ in true }
        )
        XCTAssertNil(anchor)
    }

    func testTheFirstOverlayTakesPriorityOverFloatingViews() {
        var checks: [Int] = []
        let anchor = modalInsertionAnchor(
            isOverlay: false, subviews: { [1, 2, 3] },
            isOverlayRoot: { checks.append($0); return $0 >= 2 }, floatsAbove: { _ in XCTFail(); return true }
        )
        XCTAssertEqual(anchor, 2)
        XCTAssertEqual(checks, [1, 2])
    }

    func testFloatingFallbackReadsSubviewsAgainAndStopsAtTheFirstMatch() {
        var reads = 0
        var checked: [Int] = []
        var floats: (Int) -> Bool = { _ in XCTFail(); return false }
        let anchor = modalInsertionAnchor(
            isOverlay: false, subviews: {
                reads += 1
                if reads == 1 { return [1] }
                floats = { checked.append($0); return $0 > 2 }
                return [2, 3, 4]
            },
            isOverlayRoot: { _ in false }, floatsAbove: floats
        )
        XCTAssertEqual(anchor, 3)
        XCTAssertEqual(reads, 2)
        XCTAssertEqual(checked, [2, 3])
    }

    func testOrdinarySiblingsLeaveTheNewModalOnTop() {
        let anchor = modalInsertionAnchor(
            isOverlay: false, subviews: { [1, 2] },
            isOverlayRoot: { _ in false }, floatsAbove: { _ in false }
        )
        XCTAssertNil(anchor)
    }

    func testReleasedAndRemovedSheetsLeaveTheStackInOrder() {
        var stack = ModalStack<Sheet>()
        let first = Sheet(), last = Sheet()
        stack.push(first)
        do {
            let temporary = Sheet()
            stack.push(temporary)
            stack.push(last)
            XCTAssertEqual(stack.presented.map(ObjectIdentifier.init), [first, temporary, last].map(ObjectIdentifier.init))
        }
        XCTAssertEqual(stack.presented.map(ObjectIdentifier.init), [first, last].map(ObjectIdentifier.init))
        XCTAssertTrue(stack.last(where: { _ in true }) === last)
        stack.remove(first)
        XCTAssertFalse(stack.contains { $0 === first })
        XCTAssertTrue(stack.contains { $0 === last })
        stack.remove(first)
        stack.remove(last)
        XCTAssertTrue(stack.presented.isEmpty)
    }

    func testAModalCoversTheStackUnderItButNotTheOneInsideIt() {
        final class Modal {
            let hasContent: Bool, covers: Bool
            init(content: Bool = true, covers: Bool = true) { (hasContent, self.covers) = (content, covers) }
        }
        func covered(_ presented: [Modal], inside own: Modal? = nil) -> Bool {
            modalsCoverNavigation(presented, inside: own, showsContent: \.hasContent, covers: \.covers)
        }
        let lower = Modal(), upper = Modal(), closing = Modal(content: false), elsewhere = Modal(covers: false)
        XCTAssertFalse(covered([]))
        XCTAssertTrue(covered([lower]))
        XCTAssertFalse(covered([elsewhere]))
        XCTAssertFalse(covered([lower], inside: lower))
        XCTAssertTrue(covered([lower, upper], inside: lower), "a modal above it covers it")
        XCTAssertFalse(covered([lower, upper], inside: upper))
        XCTAssertFalse(covered([lower, closing], inside: lower), "a modal without content does not count as the top one")
        XCTAssertTrue(covered([closing]), "but it still covers the stack under it")
        XCTAssertTrue(covered([lower], inside: elsewhere))
    }
}
