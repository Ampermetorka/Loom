@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class GlassWaveTests: XCTestCase {
    private let main = TestRenderWindow(0), call = TestRenderWindow(1)

    private func openTwoWindows() {
        let kept = (Desktop.windows, Desktop.window, Desktop.main.screen, RenderWindows.isAppActive, Screen.isWindowActive, GlassHost.capturing)
        addTeardownBlock { (Desktop.windows, Desktop.window, Desktop.main.screen, RenderWindows.isAppActive, Screen.isWindowActive, GlassHost.capturing) = kept }
        GlassHost.capturing = false
        Desktop.windows = [0: Desktop.main, 1: HostWindow(id: 1)]
        RenderWindows.all = [main, call]
    }

    private func wake(of window: TestRenderWindow, at time: Double) -> Double? {
        window.wake = nil
        Desktop.window = window === main ? Desktop.main : Desktop.windows[1] ?? Desktop.main
        RenderWindows.current = window
        frame(400, 100, 1, time)
        return window.wake
    }

    func testABarMovesWhileAnyWindowOfTheAppHasTheFocus() throws {
        openTwoWindows()
        main.screen = try Screen(document: LoomCompiler.compile("GlassWave(level: 1, seed: 7)"), title: "", size: CGSize(width: 400, height: 100), state: [:])
        Desktop.main.screen = main.screen
        RenderWindows.isAppActive = { false }
        XCTAssertNil(wake(of: main, at: 1), "no window has the focus")
        RenderWindows.isAppActive = { true }
        XCTAssertEqual(wake(of: main, at: 2), 1.0 / 60, "the other window has the focus")
        RenderWindows.isAppActive = { false }
        XCTAssertNil(wake(of: main, at: 3), "another app has the focus")
        Desktop.windows[1] = nil
        RenderWindows.all = [main]
        Screen.isWindowActive = { false }
        XCTAssertNil(wake(of: main, at: 4), "the only window does not have the focus")
        Screen.isWindowActive = { true }
        XCTAssertEqual(wake(of: main, at: 5), 1.0 / 60)
    }

    func testAWindowBehindIsDrawnAgainWhenTheAppComesBack() {
        openTwoWindows()
        RenderWindows.isAppActive = { false }
        _ = wake(of: main, at: 1)
        RenderWindows.isAppActive = { true }
        _ = wake(of: call, at: 2)
        XCTAssertEqual([main.redraws, call.redraws], [1, 0])
        _ = wake(of: call, at: 3)
        _ = wake(of: main, at: 4)
        XCTAssertEqual([main.redraws, call.redraws], [1, 0], "the focus stayed in the app")
        RenderWindows.isAppActive = { false }
        _ = wake(of: main, at: 5)
        XCTAssertEqual([main.redraws, call.redraws], [1, 0], "nothing is drawn for an app that rests")
        RenderWindows.isAppActive = { true }
        _ = wake(of: main, at: 6)
        XCTAssertEqual([main.redraws, call.redraws], [1, 1])
    }
}
