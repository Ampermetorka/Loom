@testable import LoomRenderer
import XCTest

final class ClockTests: XCTestCase {
    func testDelayStartsAtTheCallAfterAnIdlePeriod() {
        let clock = Clock()
        var uptime = 100.0, fired = false
        clock.uptime = { uptime }
        clock.advance(to: 1)
        uptime += 2
        clock.schedule(0.5) { fired = true }
        clock.advance(to: 3)
        XCTAssertFalse(fired)
        clock.advance(to: 3.5)
        XCTAssertTrue(fired)
    }

    func testADelaySetBeforeTheFirstFrameStartsWithThatFrame() {
        let window = Clock(), picture = Clock(), nested = Clock()
        var fired = 0, ticks = 0, cancelled = 0
        for clock in [window, picture, nested] { clock.uptime = { 100 } }
        for (clock, holds) in [(window, false), (picture, true)] { clock.advance(to: 60.5, holdsTimers: holds) }
        nested.schedule(5) { fired += 1 }
        _ = nested.timer(.every, 1) { ticks += 1 }
        let cancel = nested.timer(.every, 1) { cancelled += 1 }
        for (time, expected) in [(60.5, (0, 0)), (61.4, (0, 0)), (61.5, (0, 1)), (62.4, (0, 1)), (62.5, (0, 2)), (65.4, (0, 3)), (65.5, (1, 4)), (70, (1, 5))] {
            nested.advance(to: time, with: window)
            XCTAssertEqual([fired, ticks], [expected.0, expected.1], "\(time)")
            XCTAssertEqual([window.elapsed, picture.elapsed, nested.elapsed], [0, 60.5, time - 60.5])
            if time == 61.5 { cancel() }
        }
        XCTAssertEqual(cancelled, 1)
    }

    func testARepeatingTimerKeepsItsIntervalAtEveryFrameRate() {
        for rate in [60.0, 144] {
            for (interval, expected) in [(0.01, 1000), (0.04, 250), (0.42, 23)] {
                let clock = Clock()
                var time = 0.0, ticks = 0, late = 0
                clock.uptime = { time }
                let cancel = clock.timer(.every, interval) { ticks += 1 }
                _ = clock.timer(.every, interval) { late += 1 }
                for frame in 1...Int(rate * 10.005) {
                    time = Double(frame) / rate
                    clock.advance(to: time)
                }
                XCTAssertEqual(ticks, expected, "\(interval) at \(rate)")
                cancel()
                time += 60
                clock.advance(to: time)
                XCTAssertEqual(ticks, expected)
                XCTAssertEqual(late, expected + 1)
            }
        }
    }

    func testTheClockMovesInSmallSteps() throws {
        let clock = Clock()
        let steps = (0..<10).map { _ -> Double in
            let start = clock.uptime()
            var next = start
            while next == start { next = clock.uptime() }
            return next - start
        }
        XCTAssertLessThan(try XCTUnwrap(steps.min()), 0.002)
    }
}
