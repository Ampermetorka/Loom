#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomNavigation
@testable import LoomUI
import XCTest

final class WindowOcclusionTests: XCTestCase {
    private final class Artwork: LoomHostedArtwork {
        override func playbackChanged() {}
    }

    private let window = LoomViewWindow(size: CGSize(width: 200, height: 200))

    private func view(_ source: String = "Rect()", layers: LoomHostedLayerFactory? = nil) throws -> LoomView {
        let view = LoomView(document: try LoomCompiler.compile(source), context: LoomUIContext(theme: .light, localize: { $0 }), frame: CGRect(x: 0, y: 0, width: 100, height: 100), layers: layers, trust: .app)
        window.root.addSubview(view)
        return view
    }

    override func setUp() {
        super.setUp()
        LoomFrameClock.assumeVisible = false
    }

    override func tearDown() {
        LoomFrameClock.assumeVisible = false
        super.tearDown()
    }

    func testAWindowShowsFramesOnlyWhenVisibleUncoveredAndNotMinimized() throws {
        let view = try view()
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
        let system = TestWindowSystem()
        window.system = system
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
        system.occluded = false
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
        system.occluded = true
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: false))
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: true))
        system.occluded = nil
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
        window.isMiniaturized = true
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: false))
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: true))
        window.isMiniaturized = false
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
        window.isVisible = false
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: true))
        window.isVisible = true
        XCTAssertTrue(view.showsFrames(ignoringOcclusion: false))
    }

    func testHiddenAndEmptyViewsDoNotShowFrames() throws {
        let view = try view()
        view.isHidden = true
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: true))
        view.isHidden = false
        view.frame = .zero
        XCTAssertFalse(view.showsFrames(ignoringOcclusion: true))
    }

    private func followsTheWindow(_ system: TestWindowSystem, line: UInt = #line, _ runs: () -> Bool) {
        func occlude(_ occluded: Bool?) {
            system.occluded = occluded
            NotificationCenter.default.post(name: LoomViewWindow.didChangeOcclusionStateNotification, object: window)
        }
        occlude(true)
        XCTAssertFalse(runs(), line: line)
        occlude(false)
        XCTAssertTrue(runs(), line: line)
        window.isMiniaturized = true
        XCTAssertFalse(runs(), line: line)
        window.isMiniaturized = false
        XCTAssertTrue(runs(), line: line)
        window.isVisible = false
        XCTAssertFalse(runs(), line: line)
        window.isVisible = true
        XCTAssertTrue(runs(), line: line)
        occlude(true)
        XCTAssertFalse(runs(), line: line)
        occlude(nil)
        XCTAssertTrue(runs(), line: line)
    }

    func testAPageDoesNotCountFramesWhileItsViewIsHidden() throws {
        let view = try view("import time\nstate ms = 0 from time.frame()\nRect()")
        let clock = LoomFrameClock(view: view)
        let stop = clock.add(maxFps: 0) { _ in }
        defer { stop() }
        let page = try XCTUnwrap(view.runtime.pageSession)
        for (hidden, times, counted) in [(false, [0, 0.1], 100), (true, [5, 5.1], 100), (false, [10, 10.1], 200)] {
            view.isHidden = hidden
            clock.refresh()
            for time in times {
                XCTAssertTrue(page.render([.double(100), .double(100), .double(page.clock + 100 + time), .int(1), .double(1), .int(0), .null, .int(0)], []))
            }
            XCTAssertEqual(view.runtime.value(of: "ms"), .int(counted))
        }
    }

    func testFramesStopWhenCoveredAndStartAgainWhenWindowReturns() throws {
        let view = try view(), system = TestWindowSystem()
        window.system = system
        let clock = LoomFrameClock(view: view)
        let stop = clock.add(maxFps: 0) { _ in }
        defer { stop() }
        XCTAssertTrue(clock.isRunning)
        followsTheWindow(system) { clock.isRunning }
    }

    func testViewFramesSkipTicksWhileCoveredOrMinimizedAndResumeWhenBack() throws {
        let view = try view(), system = TestWindowSystem()
        window.system = system
        var ticks: [Double] = []
        let stop = view.loomFrames(maxFps: 10) { ticks.append($0) }
        defer { stop() }
        let start = LoomHostMotion.now() + 1
        LoomHostMotion.advance(to: start)
        XCTAssertEqual(ticks.count, 1)
        system.occluded = true
        LoomHostMotion.advance(to: start + 1)
        XCTAssertEqual(ticks.count, 1)
        LoomFrameClock.assumeVisible = true
        LoomHostMotion.advance(to: start + 1)
        XCTAssertEqual(ticks.count, 2)
        LoomFrameClock.assumeVisible = false
        window.isMiniaturized = true
        LoomHostMotion.advance(to: start + 2)
        XCTAssertEqual(ticks.count, 2)
        system.occluded = false
        window.isMiniaturized = false
        LoomHostMotion.advance(to: start + 2)
        XCTAssertEqual(ticks.count, 3)
    }

    func testMediaStopsInCoveredMinimizedAndHiddenWindows() throws {
        let artwork = Artwork(), system = TestWindowSystem()
        let view = try view("Media(\"clip\").frame(width: 40, height: 30)") { _ in artwork }
        view.updateNow()
        XCTAssertTrue(artwork.isPlayable)
        window.system = system
        followsTheWindow(system) { artwork.isPlayable }
        window.isKeyWindow = false
        XCTAssertFalse(artwork.isPlayable)
        window.isKeyWindow = true
        XCTAssertTrue(artwork.isPlayable)
    }
}
#endif
