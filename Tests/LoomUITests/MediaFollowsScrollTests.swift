import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class MediaFollowsScrollTests: LoomUITestCase {
    private func makeView(follow: Bool) throws -> LoomView {
        let view = try loomView(#"""
        state rows = []
        ScrollView(anchor: .bottom) {
            List(spacing: 0) {
                for r in rows key r { Media("row:\(r)").frame(height: 50).fillWidth().id("m\(r)") }
            }
        }
        """#, width: 300, height: 400, encoded: true)
        view.hostedViewsFollowScroll = false
        view.mediaFollowsScroll = follow
        view.media = { _, _ in EmptyControl() }
        keepWindow(view, frame: NSRect(x: 0, y: 0, width: 300, height: 400), deferred: true)
        set(view, "rows", .list((1...40).map { .int($0) }))
        CATransaction.flush()
        return view
    }

    private func rows(_ view: LoomView) -> [(Element, NSView)] {
        var found: [(Element, NSView)] = []
        view.runtime.root.forEachDescendant { e in
            if e.kind == .media, let v = view.nativeView(for: e) { found.append((e, v)) }
        }
        return found
    }

    func testRenderMarginsCanWidenAfterStartingNarrow() throws {
        let narrowFirst = try makeView(follow: true)
        narrowFirst.renderMargins = (0, 0)
        narrowFirst.renderMargins = (0, 240)
        let direct = try makeView(follow: true)
        direct.renderMargins = (0, 240)
        XCTAssertEqual(narrowFirst.renderMargins.keep, 240)
    }

    func testWithoutTheOptionMediaStayDirectSubviews() throws {
        let view = try makeView(follow: false)
        for (e, v) in rows(view) {
            XCTAssertTrue(v.superview === view)
            XCTAssertEqual(v.frame, view.rect(of: e))
        }
    }
}
