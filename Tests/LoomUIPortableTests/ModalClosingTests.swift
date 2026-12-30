import CLoomBridge
import LoomCore
import XCTest
@testable import LoomUI

final class ModalClosingTests: XCTestCase {
    private final class Window {}
    private final class Overlay {}

    private final class Sheet: ModalDismissing {
        weak var window: Window?
        var isClosing = false
        let key: String?
        let isClosable: Bool
        let overlayPresentation: Overlay?
        let passive: Bool
        var onClose: () -> Void = {}

        init(_ window: Window?, key: String? = nil, closable: Bool = true, overlay: Overlay? = nil, passive: Bool = false) {
            self.window = window
            self.key = key
            isClosable = closable
            overlayPresentation = overlay
            self.passive = passive
        }

        func isPresented(in window: Window) -> Bool { self.window === window }
        func member(in window: Window?, dims: Bool) -> LoomModalMember {
            LoomModalMember(here: self.window === window, shown: window.map(isPresented) == true, closing: isClosing, blocks: !passive, attached: true, full: false, blur: false, setsBlur: false, alpha: 0)
        }

        func close() {
            isClosing = true
            window = nil
            onClose()
        }
    }

    private let window = Window()
    private let other = Window()

    private func stack(_ sheets: [Sheet]) -> ModalStack<Sheet> {
        var stack = ModalStack<Sheet>()
        sheets.forEach { stack.push($0) }
        return stack
    }

    private func same(_ found: some Sequence<Sheet>, _ expected: [Sheet], line: UInt = #line) {
        XCTAssertEqual(found.map(ObjectIdentifier.init), expected.map(ObjectIdentifier.init), line: line)
    }

    func testAKeyReplacesOnlyItsOwnModalsOfTheSameWindow() {
        let overlay = Overlay()
        let sheets = [Sheet(window, key: "a"), Sheet(window, key: "b"), Sheet(other, key: "a"), Sheet(window, key: "a", overlay: overlay), Sheet(window), Sheet(window, key: "a")]
        let stack = stack(sheets)
        same(stack.replaced(by: "a", in: window, overlay: nil), [sheets[0], sheets[5]])
        same(stack.replaced(by: "a", in: window, overlay: overlay), [])
        same(stack.replaced(by: nil, in: window, overlay: nil), [])
        same(stack.replaced(by: "c", in: window, overlay: nil), [])
    }

    func testClosingAllSkipsLockedModalsAndOtherWindows() {
        let sheets = [Sheet(window), Sheet(window, closable: false), Sheet(other)]
        let stack = stack(sheets)
        same(stack.closable(in: window), [sheets[0]])
        same(stack.closable(in: nil), [sheets[0], sheets[2]])
    }

    func testAModalThatLeavesWhileOthersCloseIsNotClosedAgain() {
        let first = Sheet(window), second = Sheet(window)
        let stack = stack([first, second])
        first.onClose = { second.window = nil }
        var closed: [ObjectIdentifier] = []
        for sheet in stack.closable(in: window) {
            closed.append(ObjectIdentifier(sheet))
            sheet.close()
        }
        XCTAssertEqual(closed, [ObjectIdentifier(first)])
    }

    func testAnOverlayFindsItsModalsAndOnlyActiveOnesBlockInput() {
        let overlay = Overlay()
        let sheets = [Sheet(window, overlay: overlay), Sheet(window), Sheet(other, overlay: Overlay()), Sheet(other, passive: true)]
        let stack = stack(sheets)
        same(stack.presented(over: overlay), [sheets[0]])
        XCTAssertTrue(stack.order(in: window).top === sheets[1])
        XCTAssertTrue(stack.order(in: other).top === sheets[2])
        sheets[2].isClosing = true
        XCTAssertNil(stack.order(in: other).top)
    }

    func testEachWayToCloseEndsInItsOwnStep() {
        let target = CGRect(x: 1, y: 2, width: 3, height: 4)
        XCTAssertEqual(ModalClosing(.after(0), hasLayer: true), .now)
        XCTAssertEqual(ModalClosing(.after(0.3), hasLayer: false), .later(0.3))
        XCTAssertEqual(ModalClosing(.common, hasLayer: true), .fade(flight: nil))
        XCTAssertEqual(ModalClosing(.withoutMorph, hasLayer: true), .fade(flight: nil))
        XCTAssertEqual(ModalClosing(.flight(to: target), hasLayer: true), .fade(flight: target))
        for request in [ModalClosing.Request.common, .withoutMorph, .flight(to: target)] {
            XCTAssertEqual(ModalClosing(request, hasLayer: false), .now)
        }
    }

    func testContentLeavesOnlyBorrowedContainers() {
        XCTAssertTrue(ModalClosing.dropsContent(preservesFocus: true, isInside: true))
        XCTAssertFalse(ModalClosing.dropsContent(preservesFocus: false, isInside: true))
        XCTAssertFalse(ModalClosing.dropsContent(preservesFocus: true, isInside: false))
    }
}
