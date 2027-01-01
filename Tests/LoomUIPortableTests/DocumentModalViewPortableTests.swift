#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@_spi(LoomDesktop) @testable import LoomUI
import XCTest

final class DocumentModalViewPortableTests: XCTestCase {
    private let window = LoomViewWindow(size: CGSize(width: 500, height: 400))

    private func open(_ facts: LoomRecord = ["animated": false]) throws -> TestSheet {
        let sheet = TestSheet(try LoomCompiler.compile("""
        state modal = nil
        state shown = true
        state bw = 500
        state bh = 400
        state requested = [200, 120]
        ZStack(alignment: .topLeading) {
            Spacer().fillWidth().fillHeight().onTap { emit("background") }
            if shown {
                VStack {
                    Media("modal:content").fillWidth().fillHeight().id("modal.content")
                }.frame(width: requested[0], height: requested[1]).id("modal.container")
            }
        }.fillWidth().fillHeight()
        """), facts)
        sheet.content.frame.size = CGSize(width: 200, height: 120)
        sheet.open(in: window)
        return sheet
    }

    func testTheBoxStaysWithItsContainerAndTheContentStaysInTheBox() throws {
        let sheet = try open(), view: LoomView = sheet.view, frame: ModalFrame = sheet.sheet.frame, box = sheet.box
        defer { sheet.close() }
        XCTAssertTrue(view.nativesFollowPaintOrder && box.followsElementFrame)
        XCTAssertEqual(view.backgroundToken, "clear")
        XCTAssertFalse(view.acceptsFocus)
        XCTAssertNotNil(view.usesWindowPointerForPressTarget)
        let container = try XCTUnwrap(view.element(id: "modal.container"))
        XCTAssertTrue(box.superview === view)
        XCTAssertEqual(box.frame, CGRect(x: 0, y: 0, width: 200, height: 120))
        XCTAssertEqual(view.presentedElements.map(ObjectIdentifier.init), [ObjectIdentifier(container)])
        XCTAssertTrue(sheet.content.isDescendant(of: box))

        box.removeFromSuperview()
        frame.reattach(LoomHostView(frame: .zero))
        XCTAssertNil(box.superview)
        frame.reattach(box)
        XCTAssertTrue(box.superview === view)
        XCTAssertEqual(box.frame, frame.boxFrame)

        sheet.set(["shown": false])
        XCTAssertNil(box.superview)
        XCTAssertTrue(view.presentedElements.isEmpty)
        sheet.set(["shown": true])
        XCTAssertTrue(box.superview === view)

        window.root.frame.size = CGSize(width: 640, height: 480)
        XCTAssertEqual(sheet.events.filter { $0 == "resized" }.count, 1)
        XCTAssertEqual(["bw", "bh"].map { view.value(of: $0) }, [.double(640), .double(480)])
        XCTAssertEqual(view.frame, window.root.bounds)
    }

    func testASheetThatLetsThePointerThroughKeepsOnlyItsBox() throws {
        let page = LoomHostView(frame: window.root.bounds)
        window.root.addSubview(page)
        func hits() -> [LoomHostView?] { [CGPoint(x: 20, y: 20), CGPoint(x: 400, y: 300)].map(window.root.hitTest) }
        let sheet = try open(["redirects": true])
        XCTAssertEqual(hits(), [sheet.content, page])
        sheet.close(["redirects": true, "animated": false])
        awaitMain()
        let closing = try open()
        XCTAssertEqual(hits(), [closing.content, closing.view])
        closing.close()
        XCTAssertEqual(hits(), [closing.content, page])
        awaitMain()
        XCTAssertEqual(hits(), [page, page])
        let preview = try open(["animated": false, "focus": .null, "keys": false])
        XCTAssertEqual(hits(), [page, page])
        preview.close()
    }
}
#endif
