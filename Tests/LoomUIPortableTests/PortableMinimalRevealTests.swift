#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableMinimalRevealTests: XCTestCase {
    private final class Reveals: TestSurface, LoomViewSurface {
        var glides: [Bool] = []

        init(_ request: LoomViewSurfaceRequest) { super.init(request, visibleRowsOnly: request.context.virtualizesLists) }

        func revealRow(_ id: String, scale: CGFloat, animated: Bool, flash: Bool) -> Bool {
            glides.append(animated)
            return true
        }
    }

    private func rows(_ count: Int, _ changed: [Int: Double] = [:]) -> Value {
        let heights: [Int: Double] = [1: 52, 7: 50, 8: 48, 249: 60, 250: 52]
        return .list((0..<count).map { .record(["id": .int($0), "height": .double(changed[$0] ?? heights[$0] ?? 40)]) })
    }

    private func list(_ count: Int = 400) throws -> (LoomView, Element) {
        let source = """
        state items = []
        state other = 0
        ScrollView {
            List(spacing: 0) {
                for item in items key item.id {
                    Rect().fill("#3366cc").frame(height: item.height).fillWidth().id("r\\(item.id)")
                }
            }
        }
        """
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), initialState: ["items": rows(count)],
                            frame: CGRect(x: 0, y: 0, width: 400, height: 300), trust: .app)
        return (view, try XCTUnwrap(view.firstScroll()))
    }

    private func settle(_ view: LoomView, line: UInt = #line) {
        for _ in 0..<4 {
            awaitMain()
        }
        XCTAssertFalse(view.pendingRevealScheduled, line: line)
    }

    func testARevealWaitsForItsRowWhileTheListStays() throws {
        let (view, scroll) = try list(40)
        view.updateNow()
        view.revealMinimalWhenReady(id: "r250", edge: "bottom")
        view.updateNow()
        XCTAssertEqual(view.pendingReveal?.id, "r250")
        settle(view)
        view.runtime.set("other", .int(1))
        view.updateNow()
        XCTAssertEqual(view.pendingReveal?.id, "r250")
        view.scroll(scroll, toOffset: 900, animated: false)
        view.updateNow()
        settle(view)
        XCTAssertEqual(view.pendingReveal?.id, "r250")
        XCTAssertEqual(scroll.scrollOffset.y, 900)
        view.runtime.set("items", rows(400))
        view.updateNow()
        settle(view)
        XCTAssertNil(view.pendingReveal)
    }

    func testARevealExpiresWhenTheRowsChangeWithoutItsRow() throws {
        let (view, scroll) = try list(40)
        var ended = 0
        view.revealMinimalWhenReady(id: "r250", edge: "bottom") { ended += 1 }
        settle(view)
        XCTAssertEqual(ended, 0)
        view.runtime.set("items", rows(40, [1: 60]))
        view.updateNow()
        XCTAssertNil(view.pendingReveal)
        XCTAssertEqual(ended, 1)
        view.runtime.set("items", rows(400))
        view.updateNow()
        settle(view)
        XCTAssertEqual(scroll.scrollOffset.y, 0)
    }

    func testARevealAsksForAGlideOnlyWhereItIsSeenAndWanted() throws {
        LoomView.makeSurface = { Reveals($0) }
        defer { (LoomView.makeSurface, LoomPortableInput.shared.reducesMotion) = (nil, false) }
        for (name, prepare, animated, glides) in [("shown", { _ in }, true, true), ("reduced motion", { _ in LoomPortableInput.shared.reducesMotion = true }, true, false),
                                                  ("no window", { $0.removeFromSuperview() }, true, false), ("hidden", { $0.isHidden = true }, true, false),
                                                  ("not animated", { _ in }, false, false)] as [(String, (LoomView) -> Void, Bool, Bool)] {
            LoomPortableInput.shared.reducesMotion = false
            let (view, _) = try list(), window = LoomViewWindow(size: view.frame.size)
            window.root.addSubview(view)
            prepare(view)
            XCTAssertTrue(view.reveal(id: "r200", animated: animated))
            XCTAssertEqual(try XCTUnwrap(view.surface as? Reveals).glides, [glides], name)
        }
    }

    func testAReleasedViewEndsItsReveal() throws {
        for waits in [false, true] {
            var ended = 0
            weak var released: LoomView?
            do {
                let (view, _) = try list(40)
                view.revealMinimalWhenReady(id: "r250", edge: "bottom") { ended += 1 }
                if waits { settle(view) }
                XCTAssertEqual(ended, 0)
                released = view
            }
            XCTAssertNil(released)
            XCTAssertEqual(ended, 1)
        }
    }

    func testAnotherScrollOrDocumentEndsAWaitingReveal() throws {
        let (view, scroll) = try list(40)
        let other = try LoomCompiler.compile("Rect()"), context = LoomUIContext(theme: .light, localize: { $0 })
        for (name, end) in [("user", { view.scrollByUser(scroll, by: 40) }), ("wheel", { view.userScrolled() }), ("reveal", { _ = view.reveal(id: "r3") }),
                            ("document", { view.update(context: context, document: other) })] as [(String, () -> Void)] {
            var ended = 0
            view.revealMinimalWhenReady(id: "r250", edge: "bottom") { ended += 1 }
            settle(view)
            XCTAssertEqual(ended, 0, name)
            end()
            XCTAssertNil(view.pendingReveal, name)
            XCTAssertEqual(ended, 1, name)
        }
    }
}
#endif
