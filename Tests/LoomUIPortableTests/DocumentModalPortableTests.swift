import XCTest
import LoomCore
@testable import LoomUI

final class DocumentModalPortableTests: XCTestCase {
    private typealias Modal = LoomDocumentModal

    func testPreviewBindingsAndFullScreenPlacement() {
        var traits = Modal.Traits()
        traits.handlesAllEvents = false
        traits.focus = nil
        let preview = Modal.bindings(traits, overlay: false)
        XCTAssertEqual(preview["preview"], .bool(true))
        XCTAssertEqual(preview["blocks"], .bool(false))
        traits.contentBelow = true
        XCTAssertEqual(Modal.bindings(traits, overlay: false)["blocks"], .bool(true))
        let bounds = CGRect(x: 3, y: 4, width: 200, height: 120)
        let root = Modal.root(bounds, inset: 10, fullScreen: true, initial: .zero)
        XCTAssertEqual(root.frame("initial"), bounds)
        XCTAssertEqual(root.frame("rect"), bounds.insetBy(dx: 10, dy: 10))
        XCTAssertEqual(Modal.requested(bounds.size), .list([.double(200), .double(120)]))
    }

    func testActionOverrideAndConsumption() {
        var actions: [String] = []
        func route(_ event: String, closing: Bool = false, footer: Value? = nil, result: Modal.KeyResult? = nil) -> Modal.KeyResult {
            Modal.route(event, traits: .init(), isClosing: closing, footer: footer) {
                actions.append($0)
                return result
            }
        }
        XCTAssertEqual(route("escape", result: .invokeNext), .invokeNext)
        XCTAssertEqual(route("escape"), .invoked)
        XCTAssertEqual(route("enter"), .rejected)
        XCTAssertEqual(route("enter", footer: .record(["loading": .bool(true)])), .invoked)
        XCTAssertEqual(route("cancel", closing: true), .rejected)
        XCTAssertEqual(actions, ["askEscape", "askEscape", "askReturn"])
    }

    func testBackdropTargetsUseInstalledDuration() {
        Modal.installLayoutTokens(["modalDismiss": 375])
        defer { Modal.installLayoutTokens([:]) }
        XCTAssertEqual(Modal.metrics["dismiss"]?.asDouble, 0.375)
        XCTAssertEqual([false, true].map { Modal.dimDuration(closing: $0, animated: true) }, [.double(0.15), .double(0.375)])
        XCTAssertEqual(Modal.dimDuration(closing: true, animated: false), .int(0))
        let flight = Modal.flight(CGRect(x: 1, y: 2, width: 60, height: 40), CGRect(x: 0, y: 0, width: 30, height: 20))
        XCTAssertEqual(flight.first?.asList?.count, 3)
    }

    func testAccessibilityIncludesContentBelowRootOnlyOnce() {
        func visible(_ root: Int, passive: Bool = false, hidden: Bool = false, content: Int? = nil) -> [Int]? {
            Modal.accessibilityChildren(in: [0, 1, 2, 3], root: root, passive: passive, hidden: hidden, content: content)
        }
        XCTAssertNil(visible(4))
        XCTAssertNil(visible(2, passive: true))
        XCTAssertNil(visible(2, hidden: true))
        XCTAssertEqual(visible(2, content: 1), [1, 2, 3])
        XCTAssertEqual(visible(2, content: 3), [2, 3])
        XCTAssertEqual(visible(2, content: 5), [2, 3])
    }
}
