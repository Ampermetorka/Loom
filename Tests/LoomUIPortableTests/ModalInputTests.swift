import XCTest
@testable import LoomUI

final class ModalInputTests: XCTestCase {
    func testPassivePreviewsReceiveOnlyEscape() {
        XCTAssertEqual([nil, 53, 36, 76, 48].map(LoomDocumentModal.Input.init(keyCode:)), [.press, .escape, .enter, .enter, .key])
        for input in [LoomDocumentModal.Input.press, .escape, .enter, .key] {
            XCTAssertTrue(input.reaches(passivePreview: false))
            XCTAssertEqual(input.reaches(passivePreview: true), input == .escape)
        }
    }

    func testEachInputRunsItsOwnHandlerAndOnlyInvokedConsumesIt() {
        var calls: [String] = []
        func handler(_ name: String, _ result: LoomDocumentModal.KeyResult = .invoked) -> () -> LoomDocumentModal.KeyResult {
            { calls.append(name); return result }
        }
        let handlers = LoomDocumentModal.Bindings(any: handler("any", .invokeNext), escape: handler("escape"), enter: handler("enter", .rejected),
                                pointer: handler("pointer"), closingPress: { calls.append("closing") })
        XCTAssertTrue(handlers.consumes(.press, composing: true))
        XCTAssertEqual(calls, ["closing", "pointer"])
        calls = []
        XCTAssertFalse(handlers.consumes(.key, composing: false))
        XCTAssertTrue(handlers.consumes(.escape, composing: false))
        XCTAssertFalse(handlers.consumes(.enter, composing: false))
        XCTAssertEqual(calls, ["any", "escape", "enter"])
        for input in [LoomDocumentModal.Input.escape, .enter, .key] { XCTAssertFalse(handlers.consumes(input, composing: true)) }
        XCTAssertEqual(calls.count, 3)
        for input in [LoomDocumentModal.Input.press, .escape, .enter, .key] { XCTAssertFalse(LoomDocumentModal.Bindings().consumes(input, composing: false)) }
    }
}
