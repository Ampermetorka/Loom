#if DEBUG && os(macOS)
import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

/// What the Mac view does around a row the Rust page holds swiped open, on a page shown in a window.
final class SwipedRowPressTests: RustPageTestCase {
    private static let source = """
    state rows = [1, 2, 3]
    state text = ""
    state actions = [["id": "delete", "title": "Delete", "destructive": true]]
    VStack(spacing: 0) {
        TextField("Search", text: $text).frame(height: 30).fillWidth().id("search")
        ScrollView {
            List(spacing: 0) {
                for r in rows key r {
                    Rect().fill(.card).frame(height: 62).fillWidth()
                        .reveal(trailing: actions) { emit("reveal", action) }
                }
            }
        }.fillHeight()
    }.fillWidth().fillHeight()
    """
    private static var clock: UInt64 = 7_000_000_000_000

    private final class Emitted { var actions: [String] = [] }

    private func play(_ check: (RustPageTestCase.Hand, Emitted) throws -> Void) throws {
        _ = try playPage(Self.source, size: CGSize(width: 400, height: 330)) { hand in
            let emitted = Emitted()
            hand.view.onEmit = { [weak emitted] name, args in
                if name == "reveal" { emitted?.actions.append(args.first?.asString ?? "") }
            }
            try check(hand, emitted)
        }
    }

    /// Two fingers along the row at `point`, then off the trackpad. The speed is the events', however long the machine takes between them.
    private func swipe(_ view: LoomView, by step: CGFloat, steps: Int, at point: CGPoint) {
        view.revealSampleClock = { Double(Self.clock) / 1e9 }
        func wheel(_ finger: CGFloat, _ phase: Int64) {
            Self.clock += 50_000_000
            view.scrollWheel(with: fingerWheel(finger, phase: phase, at: Self.clock), at: point)
            CATransaction.flush()
        }
        wheel(0, 1)
        for _ in 0..<steps { wheel(step, 2) }
        wheel(0, 4)
        Self.clock += 10_000_000_000
    }

    private func openFirstRow(_ view: LoomView) {
        swipe(view, by: -30, steps: 3, at: CGPoint(x: 200, y: 61))
        RunLoop.main.run(until: Date().addingTimeInterval(1))
        view.updateNow()
        XCTAssertTrue(view.isRevealOpen, "the swipe leaves the row open")
    }

    /// A click, and whether the page took its press.
    @discardableResult private func click(_ hand: RustPageTestCase.Hand, _ x: CGFloat, _ y: CGFloat) throws -> Bool {
        try hand.send(.leftMouseDown, x, y)
        let tookIt = hand.view.rustPress
        try hand.send(.leftMouseUp, x, y)
        RunLoop.main.run(until: Date().addingTimeInterval(0.3))
        hand.view.updateNow()
        return tookIt
    }

    func testCompilesToRevealProps() throws {
        let doc = try Document(data: LoomCompiler.compile(Self.source).encoded())
        let props = doc.nodes.flatMap { $0.props.map(\.key) }
        XCTAssertTrue(props.contains(.reveal))
        XCTAssertTrue(props.contains(.onReveal))
        XCTAssertThrowsError(try LoomCompiler.compile("Rect().reveal(sideways: []) { }"))
    }

    func testTheAppsIconsStopWhenTheirButtonsAreReplacedOrGoAway() throws {
        final class Playback { var playing = false }
        try play { hand, _ in
            let view = hand.view
            var icons: [Playback] = []
            view.makeRevealIcon = { _, _, side, _ in
                let playback = Playback()
                icons.append(playback)
                return LoomRevealIcon(layer: CALayer(), size: CGSize(width: side, height: side), verticalOffset: 0) { playback.playing = $0 }
            }
            openFirstRow(view)
            let first = try XCTUnwrap(icons.first)
            XCTAssertTrue(first.playing)
            view.runtime.set("actions", .list([.record(["id": .string("delete"), "title": .string("Remove")])]))
            view.updateNow()
            XCTAssertFalse(first.playing)
            view.closeReveal(animated: false)
            view.updateNow()
            XCTAssertEqual(icons.filter(\.playing).count, 0)
        }
    }

    func testALiveViewInTheRowMovesWithItToRest() throws {
        let source = """
        ZStack(alignment: .topLeading) {
            ZStack { Media("sample").frame(width: 30, height: 30).id("clip") }.frame(height: 62).fillWidth()
                .reveal(trailing: [["id": "pin", "title": "Pin"]]) { }
        }.fillWidth().fillHeight()
        """
        // The row only has a way to rest to share while motion is on: a test machine may have it off.
        let reduceMotion = LoomAccessibilityDisplay.reduceMotion
        LoomAccessibilityDisplay.reduceMotion = { false }
        defer { LoomAccessibilityDisplay.reduceMotion = reduceMotion }
        _ = try playPage(source, size: CGSize(width: 400, height: 330)) { hand in
            let view = hand.view
            view.media = { _, _ in EmptyControl() }
            view.updateNow()
            try hand.look("mounted", after: 0.2)
            let clip = try XCTUnwrap(view.element(id: "clip"))
            XCTAssertNotNil(view.nativeView(for: clip)?.superview, "the live view is mounted")
            swipe(view, by: -20, steps: 2, at: CGPoint(x: 200, y: 31))
            // The page draws the row's way to rest at the end of this turn of the run loop, and the live view takes it there.
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
            XCTAssertTrue(view.isRevealActive, "the swipe shows the buttons")
            let native = try XCTUnwrap(view.nativeView(for: clip))
            var shown: NSView? = native, keys: [String] = []
            while let each = shown, each !== view {
                keys += each.layer?.animationKeys() ?? []
                shown = each.superview
            }
            XCTAssertTrue(keys.contains("loom.reveal.nativePosition"), "layer \(native.layer != nil), animations \(keys)")
        }
    }

    func testDeleteRunsOnTheFirstClickWhileAFieldHasTheFocus() throws {
        try play { hand, emitted in
            let view = hand.view
            let window = try XCTUnwrap(view.window)
            XCTAssertTrue(view.focusField(id: "search"))
            let typing = window.firstResponder
            openFirstRow(view)
            XCTAssertTrue(window.firstResponder === typing, "the swipe leaves the field its focus")
            XCTAssertEqual(view.rustPage?.liesOnOpenRow(CGPoint(x: 362, y: 61)), true, "the button is on the open row")
            XCTAssertTrue(try click(hand, 362, 61), "the page takes the press")
            XCTAssertEqual(emitted.actions, ["delete"])
            XCTAssertTrue(window.firstResponder === typing, "the field keeps the focus")
        }
    }

    func testAClickElsewhereOnlyClosesTheOpenRow() throws {
        try play { hand, emitted in
            let view = hand.view
            XCTAssertTrue(view.focusField(id: "search"))
            openFirstRow(view)
            try click(hand, 100, 280)
            XCTAssertEqual(emitted.actions, [])
            XCTAssertFalse(view.isRevealOpen)
        }
    }
}
#endif
