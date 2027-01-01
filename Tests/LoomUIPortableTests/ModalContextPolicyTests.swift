import XCTest
@testable import LoomNavigation
@testable import LoomUI

final class ModalContextPolicyTests: XCTestCase {
    func testNestedSourcesRestoreAfterThrowAndHostsStayWeak() throws {
        enum Stop: Error { case now }
        let context = LoomModalMorphContext.self
        let outer = LoomPlatformView(frame: .zero), inner = LoomPlatformView(frame: .zero)
        try context.withSource({ outer }) {
            context.withSource({ inner }) { XCTAssertTrue(context.current?() === inner) }
            context.withSource(host: NSObject()) { XCTAssertTrue(context.current?() === outer) }
            context.withSource(host: nil) { XCTAssertTrue(context.current?() === outer) }
            XCTAssertThrowsError(try context.withSource(nil) {
                XCTAssertNil(context.current)
                throw Stop.now
            } as Void)
            XCTAssertTrue(context.current?() === outer)
        }
        XCTAssertNil(context.current)
        var view: LoomPlatformView? = LoomPlatformView(frame: .zero)
        let source = context.withSource(host: view) { context.current }
        XCTAssertTrue(source?() === view)
        view = nil
        XCTAssertNil(source?())
    }

    func testAnchorSelectionAndWindowConversions() {
        typealias Anchor = InteractionContentAnchor
        XCTAssertNil(Anchor.child(-1, in: [1]))
        XCTAssertEqual(Anchor.child(1, in: [1, 2]), 2)
        XCTAssertNil(Anchor.child(2, in: [1, 2]))
        let rect = CGRect(x: 1, y: 2, width: 3, height: 4)
        XCTAssertNil(Anchor.resolve(in: nil as Int?, rect: rect) { _, _ in XCTFail(); return rect })
        XCTAssertNil(Anchor.resolve(in: 1, rect: .zero) { _, _ in XCTFail(); return rect })
        XCTAssertNil(Anchor.resolve(in: 1, rect: rect) { _, _ in .null })
        XCTAssertEqual(Anchor.resolve(in: 1, rect: rect) { _, r in r }, rect)
        XCTAssertNil(Anchor.frame(in: 1) { _ in .zero })
    }

    func testOnlyAFilledFiniteRectIsAnAnchor() {
        XCTAssertTrue(InteractionContentAnchor.isValid(CGRect(x: 10, y: 20, width: 30, height: 40)))
        XCTAssertTrue(InteractionContentAnchor.isValid(CGRect(x: -10, y: -20, width: 30, height: 40)))
        XCTAssertFalse(InteractionContentAnchor.isValid(.zero))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 0, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 10, height: 0)))
        XCTAssertFalse(InteractionContentAnchor.isValid(.null))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: CGFloat.nan, y: 0, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: CGFloat.nan, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: -CGFloat.infinity, y: 0, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: CGFloat.infinity, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: CGFloat.infinity, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 10, height: -CGFloat.infinity)))
    }

    func testAnyObjectCanBeASource() {
        final class View {}
        let context = LoomModalMorphContext.self
        let view = View()
        context.withSource({ view }) {
            XCTAssertTrue(context.source?() === view)
            context.withSource(host: nil) { XCTAssertTrue(context.source?() === view) }
        }
        XCTAssertNil(context.source)
    }
}
