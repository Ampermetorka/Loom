#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomNavigation
@testable import LoomUI
import XCTest

final class PortableFollowMotionTests: HeldMotionTestCase {
    private let window = LoomViewWindow(size: CGSize(width: 300, height: 300))
    private let field = LoomHostView(frame: .zero)
    private let place = CGRect(x: 30, y: 110, width: 80, height: 40)

    override func tearDown() {
        for view in window.root.subviews { view.removeFromSuperview() }
        super.tearDown()
    }

    private func card(_ modifiers: String, media: String = "", page: String = "") -> String {
        """
        state run = 1
        state other = 0
        state top = 100
        state far = 1.0
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 10 + other, height: 10)
                Media("field").frame(width: 80, height: 40).margin(leading: 10, top: 10).id("field")\(media)
            }.frame(width: 200, height: 100).margin(leading: 20, top: top)\(modifiers)
        }.frame(width: 300, height: 300)\(page)
        """
    }

    private func screen(_ source: String, opacity: Bool = true, motion: Bool = true, attached: Bool = true, trust: LoomTrust = .app) throws -> LoomView {
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), frame: window.root.bounds, trust: trust)
        view.media = { [field] _, _ in LoomHostedControl(field, opacity: opacity, motion: motion) }
        if attached { window.root.addSubview(view) }
        view.updateNow()
        return view
    }

    private func set(_ slot: String, _ value: Int, in view: LoomView) {
        view.runtime.set(slot, .int(value))
        view.updateNow()
    }

    private func assertShown(_ frame: CGRect, _ opacity: Double = 1, line: UInt = #line) {
        let shown = field.shownFrame
        for (value, expected) in [(shown.minX, frame.minX), (shown.minY, frame.minY), (shown.width, frame.width), (shown.height, frame.height)] {
            XCTAssertEqual(value, expected, accuracy: 0.001, line: line)
        }
        XCTAssertEqual(field.shownOpacity, opacity, accuracy: 0.001, line: line)
    }

    func testAControlFollowsOnlyWhatItAsksFor() throws {
        let source = card(".keyframes(y: [-50, 0], opacity: [0, 1], duration: 1, curve: \"linear\")")
        for (opacity, motion) in [(true, false), (false, true), (false, false)] {
            let view = try screen(source, opacity: opacity, motion: motion)
            assertShown(motion ? place.offsetBy(dx: 0, dy: -50) : place, opacity ? 0 : 1)
            XCTAssertEqual(LoomHostMotion.isRunning, opacity || motion)
            pass(2)
            view.removeFromSuperview()
        }
    }

    func testKeyframesAreMeasuredFromTheRestOfTheirElement() throws {
        _ = try screen(card(".scale(2).offset(x: 6).keyframes(scaleX: [1, 2], x: [0, 6], duration: 1, curve: \"linear\")"))
        XCTAssertEqual(field.frame, CGRect(x: -54, y: 70, width: 160, height: 80))
        assertShown(CGRect(x: 30, y: 70, width: 80, height: 80))
        pass(0.5)
        assertShown(CGRect(x: -12, y: 70, width: 120, height: 80))
    }

    func testKeyframesAreMirroredInARightToLeftDocument() throws {
        let view = try screen(card(".offset(x: 6).keyframes(x: [0, 6], duration: 1, curve: \"linear\", restart: run)"))
        view.userInterfaceLayoutDirection = .rightToLeft
        set("run", 2, in: view)
        XCTAssertEqual(field.frame, CGRect(x: 184, y: 110, width: 80, height: 40))
        assertShown(field.frame.offsetBy(dx: 6, dy: 0))
        pass(0.5)
        assertShown(field.frame.offsetBy(dx: 3, dy: 0))
        pass(0.6)
        XCTAssertEqual(field.shownFrame, field.frame)
    }

    func testRepeatedKeyframesAreFollowedOnlyOnTheMediaItself() throws {
        let pulse = ".keyframes(y: [0, 10], opacity: [1, 0.5], duration: 1, repeat: 1000, autoreverse: true, curve: \"linear\")"
        let around = try screen(card(pulse))
        pass(0.5)
        assertShown(place)
        XCTAssertFalse(LoomHostMotion.isRunning)
        around.removeFromSuperview()
        _ = try screen(card("", media: pulse))
        pass(0.5)
        assertShown(place.offsetBy(dx: 0, dy: 5), 0.75)
        pass(0.75)
        assertShown(place.offsetBy(dx: 0, dy: 7.5), 0.625)
        pass(1)
        assertShown(place.offsetBy(dx: 0, dy: 2.5), 0.875)
    }

    func testTheMotionStartsWhenTheDocumentIsShown() throws {
        let view = try screen(card(".keyframes(y: [-50, 0], duration: 1, curve: \"linear\")"), attached: false)
        XCTAssertEqual(field.shownFrame, place)
        pass(5)
        window.root.addSubview(view)
        assertShown(place.offsetBy(dx: 0, dy: -50))
        pass(0.5)
        assertShown(place.offsetBy(dx: 0, dy: -25))
    }

    func testAClipMovesWithTheViewThatCuts() throws {
        _ = try screen(card(".cornerRadius(40).clip().keyframes(y: [-50, 0], duration: 1, curve: \"linear\")", page: ".clip()"))
        let card = CGRect(x: 20, y: 100, width: 200, height: 100)
        XCTAssertEqual(field.viewport, card)
        XCTAssertEqual(field.roundedClips.map(\.rect), [card])
        XCTAssertEqual(field.shownClips.viewport, card.offsetBy(dx: 0, dy: -50))
        XCTAssertEqual(field.shownClips.rounded.map(\.rect), [card.offsetBy(dx: 0, dy: -50)])
        pass(1.1)
        XCTAssertEqual(field.shownClips.viewport, card)
        XCTAssertEqual(field.shownClips.rounded, field.roundedClips)
        _ = try screen(self.card(".clip()", media: ".keyframes(y: [-50, 0], duration: 1, curve: \"linear\")"))
        XCTAssertEqual(field.shownClips.viewport, card)
        assertShown(place.offsetBy(dx: 0, dy: -50))
    }

    func testAClipSlidesWithTheLayoutWhileItsKeyframesRun() throws {
        let view = try screen(card(".cornerRadius(40).clip().keyframes(y: [-50, 0], duration: 1, curve: \"linear\")"))
        pass(0.5)
        view.runtime.animateNextFlush(0.4, curve: LoomCurve(kind: .timing("linear"), duration: 0.4, delay: 0))
        set("top", 140, in: view)
        XCTAssertEqual(field.frame, place.offsetBy(dx: 0, dy: 40))
        for y in [-25, 5, 35] as [CGFloat] {
            assertShown(place.offsetBy(dx: 0, dy: y))
            XCTAssertEqual(try XCTUnwrap(field.shownClips.viewport).minY, 100 + y, accuracy: 0.001)
            XCTAssertEqual(try XCTUnwrap(field.shownClips.rounded.first).rect.minY, 100 + y, accuracy: 0.001)
            pass(0.2)
        }
    }

    func testAReleasedViewStopsAtOnce() throws {
        let view = try screen(card(".keyframes(y: [-50, 0], opacity: [0, 1], duration: 1, curve: \"linear\")"))
        let element = try XCTUnwrap(view.element(id: "field"))
        XCTAssertTrue(view.releaseNative(for: element) === field)
        XCTAssertEqual(field.shownFrame, field.frame)
        XCTAssertEqual(field.shownOpacity, 1)
    }

    func testStrangeKeyframesNeverMoveAViewToNowhere() throws {
        let view = try screen(card(".keyframes(scale: [far, 1], x: [far, 0 - far], duration: 60)", page: ".keyframes(scale: [far, 1], duration: 60)"), trust: .untrusted)
        for far in [1e300, -1e308, 1e5, 2] {
            view.runtime.set("far", .double(far))
            view.updateNow()
            XCTAssertTrue(LoomHostMotion.isRunning)
            for _ in 0 ..< 3 {
                XCTAssertTrue([field.shownFrame.minX, field.shownFrame.minY, field.shownFrame.width, field.shownFrame.height].allSatisfy { abs($0) <= 1e9 })
                pass(3.4)
            }
            XCTAssertEqual(field.shownFrame, place)
            XCTAssertFalse(LoomHostMotion.isRunning)
        }
    }
}
#endif
