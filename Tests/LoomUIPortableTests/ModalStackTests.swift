import LoomCore
import XCTest
@testable import LoomUI

final class ModalStackTests: XCTestCase {
    private final class Sheet {}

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
