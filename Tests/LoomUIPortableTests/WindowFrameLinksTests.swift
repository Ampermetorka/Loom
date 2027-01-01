#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomCoreAnimation
import LoomNavigation
@testable import LoomUI
import XCTest

final class WindowFrameLinksTests: XCTestCase {
    private final class Host {
        var time = 1.0
        var asked: [Double] = []
        private(set) lazy var frames = LoomWindowFrames(now: { [unowned self] in time }) { [unowned self] in asked.append($0) }

        var links: [String: LoomDisplayLink] = [:], frame = 0
        private var steps: [String] = []

        func add(_ name: String, _ rate: Float? = nil, _ work: @escaping () -> Void = {}) {
            links[name] = frames.makeDisplayLink { [unowned self] tick in
                steps.append(name + String(format: "%.0f-%.0f", (tick.timestamp - 1) * 60, (tick.target - 1) * 60))
                work()
            }
            set(name, rate)
        }

        func set(_ name: String, _ rate: Float?) { links[name]?.setRate(rate.map { .steady($0) }) }

        func trace(_ count: Int) -> [String] {
            (1...count).map { _ in
                (frame, steps) = (frame + 1, [])
                draw(1, at: 60)
                return steps.joined(separator: " ") + String(format: " %.1f", (asked.last ?? -1) * 60)
            }
        }

        func draw(_ count: Int, at rate: Double) {
            for _ in 0..<count {
                time += 1 / rate
                frames.step(at: time, refresh: 1 / rate)
            }
        }
    }

    private final class RefreshingHost {
        var time = LoomHostClock.now
        var drawn = 0
        var tellsRefresh = true
        private var due: Double?
        private(set) lazy var frames = LoomWindowFrames(now: { [unowned self] in time }) { [unowned self] in due = time + $0 - 0.004 }

        func refresh(_ count: Int, at rate: Double) {
            for _ in 0..<count {
                time += 1 / rate
                guard let next = due, time >= next else { continue }
                due = nil
                drawn += 1
                frames.step(at: time, refresh: tellsRefresh ? 1 / rate : 0)
            }
        }

        func refresh(_ count: Int, at rate: Double, shaking amount: Double) {
            refresh(count, at: rate) { $0 % 4 < 2 ? amount : -amount }
        }

        func refresh(_ count: Int, at rate: Double, shift: (Int) -> Double) {
            let start = time
            for frame in 1...count {
                time = start + (Double(frame) + shift(frame) - 1) / rate
                refresh(1, at: rate)
            }
        }
    }

    override func tearDown() {
        LoomWindowFrames.current = { nil }
        LoomWindowFrames.currentChanged()
        super.tearDown()
    }

    private func show(_ host: Host?) { show(host?.frames) }

    private func show(_ frames: LoomWindowFrames?) {
        LoomWindowFrames.current = { frames }
        LoomWindowFrames.currentChanged()
    }

    private func shown() -> (RefreshingHost, LoomScreenFrames) {
        let host = RefreshingHost()
        show(host.frames)
        return (host, LoomScreenFrames())
    }

    func testALinkStepsOnceInEveryFrameOfItsWindow() throws {
        let host = Host()
        var ticks: [LoomFrameTick] = []
        let link = try XCTUnwrap(host.frames.makeDisplayLink { ticks.append($0) })
        XCTAssertEqual(host.asked, [0])
        host.draw(5, at: 60)
        XCTAssertEqual(ticks.count, 5)
        XCTAssertEqual(ticks.last?.timestamp ?? 0, host.time, accuracy: 1e-6)
        XCTAssertEqual(ticks.last.map { $0.target - $0.timestamp } ?? 0, 1.0 / 60, accuracy: 1e-6)
        XCTAssertEqual(host.asked, Array(repeating: 0, count: 6))
        link.invalidate()
    }

    func testAWindowIsAskedForNoFramesWithoutARunningLink() throws {
        let host = Host(), frames = LoomScreenFrames()
        show(host)
        host.draw(3, at: 60)
        let paused = frames.link(maxFps: 0, paused: true) { _ in }
        host.draw(3, at: 60)
        XCTAssertEqual(host.asked, [])
        paused.isPaused = false
        host.draw(3, at: 60)
        XCTAssertFalse(host.asked.isEmpty)
        paused.isPaused = true
        XCTAssertFalse(host.frames.isRunning)
        host.asked = []
        host.draw(3, at: 60)
        host.time += 5
        host.frames.stepWithoutFrames()
        XCTAssertEqual(host.asked, [])
        var dropped = host.frames.makeDisplayLink { _ in }
        XCTAssertNotNil(dropped)
        dropped = nil
        XCTAssertFalse(host.frames.isRunning)
    }

    func testASlowLinkAsksForTheFrameItNeeds() throws {
        let host = Host()
        var ticks = 0
        let link = try XCTUnwrap(host.frames.makeDisplayLink { _ in ticks += 1 })
        link.setRate(.steady(20))
        host.draw(60, at: 60)
        XCTAssertEqual(ticks, 20)
        XCTAssertEqual(try XCTUnwrap(host.asked.max()), 2.4 / 60 + 0.004, accuracy: 1e-5)
        host.asked = []
        host.draw(30, at: 60)
        XCTAssertFalse(host.asked.contains(0))
        link.invalidate()
    }

    func testALinkEndsOthersAndStartsOneInItsStep() {
        let host = Host()
        host.add("a", 30)
        host.add("b") {
            if host.frame == 2 {
                host.links["a"]?.invalidate()
                host.links["d"] = nil
                host.add("e", 20)
            }
            if host.frame == 5 { host.links["b"]?.invalidate() }
        }
        host.add("c", 20)
        host.add("d")
        XCTAssertEqual(host.trace(12), ["a1-2 b1-2 c1-2 d1-2 0.0", "b2-3 d2-3 0.0", "b3-4 e3-4 0.0", "b4-5 c2-5 0.0", "b5-6 0.6", "e4-7 0.6", "c5-8 1.6", " 0.6", "e7-10 0.6", "c8-11 1.6", " 0.6", "e10-13 0.6"])
        host.links = [:]
        XCTAssertEqual(host.asked.last, .infinity)
    }

    func testALinkStepsItsWindowAgainAndEndsAnotherLinkInItsStep() {
        let host = Host()
        host.add("a")
        host.add("b") {
            guard host.frame == 3, let first = host.links.removeValue(forKey: "a") else { return }
            first.invalidate()
            host.draw(1, at: 60)
            host.links["d"]?.invalidate()
        }
        host.add("c", 30) {
            guard host.frame > 5 else { return }
            host.frame = 0
            host.draw(3, at: 60)
        }
        host.add("d")
        host.add("e")
        XCTAssertEqual(host.trace(5), ["a1-2 b1-2 c1-2 d1-2 e1-2 0.0", "a2-3 b2-3 d2-3 e2-3 0.0", "a3-4 b3-4 b4-5 c2-5 d3-5 e3-5 0.0", "b5-6 e5-6 0.0", "b6-7 c5-7 e6-7 0.0"])
        (host.links["b"], host.links["e"]) = (nil, nil)
        XCTAssertEqual(host.trace(2), [" 0.6", "c7-9 c9-11 3.6"])
        host.links = [:]
        XCTAssertEqual(host.asked.last, .infinity)
    }

    func testALinkChangesTheRateOfOthersInItsStep() {
        let host = Host()
        host.add("a", 20)
        host.add("b", 30) {
            if host.frame == 3 { ["a", "c"].forEach { host.set($0, 30) } }
        }
        host.add("c", 20)
        XCTAssertEqual(host.trace(6), ["a1-2 b1-2 c1-2 1.6", " 0.6", "b2-4 c2-4 0.0", "a2-5 0.6", "b4-6 c4-6 0.6", "a5-7 0.6"])
        host.links = [:]
        XCTAssertEqual(host.asked.last, .infinity)
    }

    func testALinkSlowsTheNextOneInItsStep() {
        for always in [true, false] {
            let host = Host()
            host.add("a") { if always || host.frame == 2 { host.set("b", 1) } }
            host.add("b")
            let seen = (1...61).filter { _ in
                if always { host.set("b", nil) }
                return host.trace(1)[0].contains("b")
            }
            XCTAssertEqual(seen, [1, 61], "\(always)")
            host.links = [:]
            XCTAssertEqual(host.asked.last, .infinity)
        }
    }

    func testAChangedLinkTellsNoChangeOfTheScreenWhileFramesCome() {
        let host = Host()
        host.add("a")
        host.draw(1, at: 60)
        var told = 0
        let end = LoomPlatformScreens.observe { told += 1 }
        host.set("a", 30)
        for (later, expected) in [(0.01, 0), (0.09, 1)] {
            host.time += later
            host.frames.stepWithoutFrames()
            XCTAssertEqual(told, expected)
        }
        end()
        host.links = [:]
        XCTAssertEqual(host.asked.last, .infinity)
    }

    func testLinksFollowTheRateOfTheScreen() {
        let host = Host(), frames = LoomScreenFrames()
        show(host)
        var full = 0, sixty = 0
        let first = frames.link(maxFps: 0) { _ in full += 1 }, second = frames.link(maxFps: 60) { _ in sixty += 1 }
        host.draw(20, at: 144)
        XCTAssertEqual(host.frames.frameRate, 144)
        (full, sixty) = (0, 0)
        host.draw(144, at: 144)
        XCTAssertEqual(full, 144)
        XCTAssertEqual(sixty, 48)
        host.draw(20, at: 60)
        XCTAssertEqual(host.frames.frameRate, 60)
        first.invalidate()
        second.invalidate()
    }

    private func view(in host: RefreshingHost) throws -> LoomView {
        let window = LoomViewWindow(size: CGSize(width: 100, height: 100))
        let view = LoomView(document: try LoomCompiler.compile("Text(\"A\")"), context: LoomUIContext(theme: .light, localize: { $0 }), frame: window.root.bounds, trust: .app)
        window.frameScreen = host.frames
        window.root.addSubview(view)
        addTeardownBlock { _ = window }
        return view
    }

    func testTheFrameClockAndTheScreenFramesGiveTheSameSteps() throws {
        for (rate, sixty, most) in [(60, 60, 60), (75, 38, 75), (100, 50, 100), (120, 60, 120), (144, 48, 144), (165, 55, 83), (240, 60, 120)] {
            let host = RefreshingHost(), other = RefreshingHost(), frames = LoomScreenFrames()
            var clock = 0, screen = 0, fast = 0
            let shown = try view(in: host), slow = LoomFrameClock(view: shown), quick = LoomFrameClock(view: shown)
            let stop = slow.add(maxFps: 60) { _ in clock += 1 }
            show(other.frames)
            let link = frames.link(maxFps: 60) { _ in screen += 1 }
            for each in [host, other] { each.refresh(30, at: Double(rate)) }
            (clock, screen, host.drawn, other.drawn) = (0, 0, 0, 0)
            for each in [host, other] { each.refresh(rate, at: Double(rate)) }
            XCTAssertEqual(Double(clock), Double(sixty), accuracy: 1, "\(rate) Hz")
            XCTAssertEqual(Double(screen), Double(sixty), accuracy: 1, "\(rate) Hz")
            XCTAssertEqual([host.drawn, other.drawn], [clock, screen], "\(rate) Hz")
            stop()
            link.invalidate()
            let full = quick.add(maxFps: 0, fast: true) { _ in fast += 1 }
            host.refresh(rate, at: Double(rate))
            XCTAssertEqual(Double(fast), Double(most), accuracy: 1, "\(rate) Hz")
            full()
        }
    }

    func testFramesThatComeUnevenlyLoseNoStep() {
        let (host, frames) = shown()
        var ticks = 0
        let link = frames.link(maxFps: 60) { _ in ticks += 1 }
        host.refresh(120, at: 60) { [0, 0.18, -0.16, 0.1][$0 % 4] }
        XCTAssertEqual([ticks, host.drawn], [120, 120])
        link.invalidate()
    }

    func testAnEarlyFrameStepsASixtyStepLink() {
        let (host, frames) = shown()
        var ticks = 0
        let link = frames.link(maxFps: 60) { _ in ticks += 1 }
        host.refresh(60, at: 60) { $0 > 30 ? -0.6 : 0 }
        XCTAssertEqual(ticks, 60)
        link.invalidate()
    }

    func testEveryLimitGetsTheStepsOfTheRuleSharedWithTheMac() {
        func ticks(every interval: Double, at rate: Double) -> Double { rate / max(1, (rate * interval * 0.9 - 1e-9).rounded(.up)) }
        var fewerThanATimer: [String: Double] = [:]
        for (rate, known) in [60.0, 75, 100, 100.003, 120, 143, 144, 165, 200.02, 240].flatMap({ [($0, true), ($0, false)] }) where known || Int(rate) % 100 != 0 {
            for limit in [10.0, 20, 24, 25, 30, 60] {
                for amount in [0, 0.15] where known || amount == 0 {
                    let (host, frames) = shown(), name = "\(Int(limit)) at \(Int(rate)) Hz"
                    host.tellsRefresh = known
                    var steps = 0
                    let link = frames.link(maxFps: limit) { _ in steps += 1 }
                    host.refresh(Int(rate), at: rate, shaking: amount)
                    if known, rate == 60, limit == 30, amount == 0 { XCTAssertEqual([steps, host.drawn], [30, 30], "from the first frame") }
                    (steps, host.drawn) = (0, 0)
                    host.refresh(Int(rate) * 4, at: rate, shaking: amount)
                    let timer = ticks(every: 1 / limit, at: 60)
                    let expected = ticks(every: known ? 1 / limit : 1 / timer, at: rate.rounded())
                    XCTAssertEqual(Double(steps) / 4, expected, accuracy: 0.5, "\(name), known \(known), \(amount)")
                    if known || limit < 60 { XCTAssertEqual(steps, host.drawn, "\(name), known \(known), \(amount)") }
                    if known, expected < timer - 0.01 { fewerThanATimer[name] = (expected * 10).rounded() / 10 }
                    link.invalidate()
                    host.drawn = 0
                    host.refresh(Int(rate), at: rate)
                    XCTAssertEqual(host.drawn, 0, "\(name) after the end")
                }
            }
        }
        XCTAssertEqual(fewerThanATimer, ["20 at 75 Hz": 18.8, "30 at 75 Hz": 25.0, "60 at 75 Hz": 37.5, "60 at 100 Hz": 50.0, "30 at 143 Hz": 28.6, "60 at 143 Hz": 47.7, "30 at 144 Hz": 28.8, "60 at 144 Hz": 48.0, "60 at 165 Hz": 55.0])
    }

    func testAnUnknownRateOnTheEdgeOfTheRuleKeepsTheTime() {
        for amount in [0, 0.05, 0.15] {
            let (host, frames) = shown()
            host.tellsRefresh = false
            var steps = 0, played = 0.0
            let link = frames.link(maxFps: 30) { (steps, played) = (steps + 1, played + $0) }
            host.refresh(100, at: 100, shaking: amount)
            (steps, played) = (0, 0)
            let start = host.time
            host.refresh(400, at: 100, shaking: amount)
            XCTAssertTrue((99...134).contains(steps), "\(steps), \(amount)")
            XCTAssertEqual(played, host.time - start, accuracy: 0.08, "\(amount)")
            link.invalidate()
        }
    }

    func testALinkThatStartsBesideASlowOneBeginsWithOneStep() {
        for (limit, first) in [(0.0, 1.0 / 60), (60, 1.0 / 60), (30, 1.0 / 30)] {
            let (host, frames) = shown()
            var played: [Double] = []
            let slow = frames.link(maxFps: 10) { _ in }
            host.refresh(65, at: 60)
            let link = frames.link(maxFps: limit) { played.append($0) }
            host.refresh(12, at: 60)
            XCTAssertEqual(played.first ?? 0, first, accuracy: 1e-6, "\(limit)")
            XCTAssertLessThan(played.max() ?? 1, first * 1.1, "\(limit)")
            slow.invalidate()
            link.invalidate()
        }
    }

    func testTheTimeOfTheStepsIsTheTimeThatPassed() {
        for (rate, limit) in [60.0, 75, 144].flatMap({ rate in [0.0, 10, 24, 30, 60].map { (rate, $0) } }) {
            let (host, frames) = shown()
            var played = 0.0
            let link = frames.link(maxFps: limit) { played += $0 }
            host.refresh(Int(rate), at: rate)
            var start = host.time
            played = 0
            host.refresh(Int(rate) * 3, at: rate)
            XCTAssertEqual(played, host.time - start, accuracy: 0.11, "\(limit) at \(rate) Hz")
            (start, played) = (host.time, 0)
            for _ in 0..<33 {
                host.time += 1.0 / 11
                host.frames.stepWithoutFrames()
            }
            XCTAssertEqual(played, host.time - start, accuracy: 0.11, "\(limit) without frames")
            link.invalidate()
        }
    }

    func testALimitedLinkAddsUpToASecondHereAndKeepsItsNominalDurationOnTheMac() {
        for (givesPassedTime, expected) in [(LoomScreenFrames().givesPassedTime, 1.0), (false, 48.0 / 60)] {
            let (host, frames) = shown()
            frames.givesPassedTime = givesPassedTime
            var played: [Double] = []
            let link = frames.link(maxFps: 60) { played.append($0) }
            host.refresh(144, at: 144)
            played = []
            host.refresh(144, at: 144)
            XCTAssertEqual(played.reduce(0, +), expected, accuracy: 0.025)
            if !givesPassedTime { XCTAssertEqual(Set(played), [1.0 / 60]) }
            link.invalidate()
        }
    }

    func testTheTimeOfAClockIsTheTimeThatPassedWithoutFrames() throws {
        let host = RefreshingHost(), shown = try view(in: host), clock = LoomFrameClock(view: shown)
        var played = 0.0
        let stop = clock.add(maxFps: 0) { played += $0 }
        host.refresh(60, at: 60)
        let start = host.time
        played = 0
        for _ in 0..<33 {
            host.time += 1.0 / 11
            host.frames.stepWithoutFrames()
        }
        XCTAssertEqual(played, host.time - start, accuracy: 0.02)
        stop()
    }

    func testTheTimeOfALinkNeverGoesBack() throws {
        let changes: [(String, LoomFrameRatePreference?, Double, LoomFrameRatePreference?, Double)] = [
            ("60 to 144 Hz", nil, 60, nil, 144), ("60 to 240 Hz", nil, 60, nil, 240), ("240 to 60 Hz", nil, 240, nil, 60),
            ("20 to every frame", .steady(20), 60, nil, 60), ("every frame to 20", nil, 60, .steady(20), 60), ("30 at 60 to 144 Hz", .steady(30), 60, .steady(28.8), 144)
        ]
        for (name, before, first, after, second) in changes {
            for amount in [0, 0.2] {
                for lead in 20...23 {
                    let host = RefreshingHost()
                    var ticks: [LoomFrameTick] = []
                    let link = try XCTUnwrap(host.frames.makeDisplayLink { ticks.append($0) })
                    link.setRate(before)
                    host.refresh(lead, at: first, shaking: amount)
                    link.setRate(after)
                    let start = host.time, count = ticks.count
                    host.refresh(Int(second), at: second, shaking: amount)
                    XCTAssertEqual(ticks.map(\.target), ticks.map(\.target).sorted(), "\(name), \(lead), \(amount)")
                    XCTAssertTrue(ticks.allSatisfy { $0.timestamp <= $0.target }, "\(name), \(lead), \(amount)")
                    XCTAssertGreaterThan(ticks.count, count, "\(name), \(lead), \(amount)")
                    XCTAssertEqual((ticks.last?.target ?? 0) - start, 1, accuracy: 0.06, "\(name), \(lead), \(amount)")
                    link.invalidate()
                }
            }
        }
    }

    func testALinkFollowsAScreenThatIsFasterThanItsRate() {
        let (host, frames) = shown()
        var steps = 0, latest = 0.0
        let link = frames.link(maxFps: 30) { _ in (steps, latest) = (steps + 1, frames.frameTime) }
        for _ in 0..<5994 {
            host.time += 1 / 59.94 - 1.0 / 59
            host.refresh(1, at: 59)
        }
        XCTAssertEqual(Double(steps) / 100, 29.97, accuracy: 1)
        XCTAssertEqual(latest, host.time, accuracy: 0.06)
        link.invalidate()
    }

    func testTheHostIsToldWhenTheLastLinkEnds() throws {
        let host = Host()
        let first = try XCTUnwrap(host.frames.makeDisplayLink { _ in }), second = try XCTUnwrap(host.frames.makeDisplayLink { _ in })
        host.draw(2, at: 60)
        host.asked = []
        first.invalidate()
        XCTAssertEqual(host.asked, [0])
        second.invalidate()
        XCTAssertEqual(host.asked, [0, .infinity])
    }

    func testAClockThatStartedBeforeItsWindowHadFramesTakesThem() throws {
        let host = Host(), window = LoomViewWindow(size: CGSize(width: 100, height: 100))
        let view = LoomView(document: try LoomCompiler.compile("Text(\"A\")"), context: LoomUIContext(theme: .light, localize: { $0 }), frame: window.root.bounds, trust: .app)
        window.root.addSubview(view)
        let clock = LoomFrameClock(view: view)
        var ticks = 0
        let stop = clock.add(maxFps: 0) { _ in ticks += 1 }
        XCTAssertTrue(clock.isRunning)
        XCTAssertFalse(host.frames.isRunning)
        window.frameScreen = host.frames
        XCTAssertTrue(host.frames.isRunning)
        awaitMain(after: 0.08)
        XCTAssertEqual(ticks, 0)
        host.draw(3, at: 60)
        XCTAssertEqual(ticks, 3)
        stop()
        XCTAssertFalse(host.frames.isRunning)
    }

    func testATweenEndsInAWindowThatGetsNoFrames() {
        let frames = LoomScreenFrames(), window = LoomWindowFrames { _ in }
        show(window)
        let ended = expectation(description: "ended")
        var steps = 0
        let tween = LoomTween(duration: 0.3, from: 0, to: 1, frames: frames, update: { _ in steps += 1 }, completion: { ended.fulfill() })
        wait(for: [ended], timeout: 5)
        XCTAssertFalse(tween.isRunning)
        XCTAssertLessThan(steps, 8)
    }

    func testLinksMoveToTheWindowInFront() {
        let first = Host(), second = Host(), frames = LoomScreenFrames()
        show(first)
        var steps: [Double] = [], times: [Double] = []
        let link = frames.link(maxFps: 0) {
            steps.append($0)
            times.append(frames.frameTime)
        }
        first.draw(2, at: 60)
        (second.time, steps) = (first.time, [])
        show(second)
        first.draw(2, at: 60)
        XCTAssertEqual(steps, [])
        XCTAssertFalse(first.frames.isRunning)
        second.draw(20, at: 144)
        XCTAssertTrue((18...20).contains(steps.count), "\(steps.count)")
        XCTAssertGreaterThan(steps.min() ?? 0, 0)
        XCTAssertEqual(times, times.sorted())
        XCTAssertEqual(steps.reduce(0, +), 20.0 / 144 + 1.0 / 144 - 1.0 / 60, accuracy: 0.003)
        XCTAssertEqual([first.frames.frameRate, second.frames.frameRate], [60, 144])
        link.invalidate()
        XCTAssertFalse(second.frames.isRunning)
    }

    func testTheTimerEndsWhenAWindowComes() {
        let host = Host(), frames = LoomScreenFrames()
        var ticks = 0
        let link = frames.link(maxFps: 0) { _ in ticks += 1 }
        show(host)
        ticks = 0
        awaitMain(after: 0.09)
        XCTAssertEqual(ticks, 0)
        host.draw(3, at: 60)
        XCTAssertEqual(ticks, 3)
        link.invalidate()
    }

    func testAViewTakesTheFramesOfItsWindow() throws {
        let host = Host(), window = LoomViewWindow(size: CGSize(width: 100, height: 100))
        let view = LoomView(document: try LoomCompiler.compile("Text(\"A\")"), context: LoomUIContext(theme: .light, localize: { $0 }), frame: window.root.bounds, trust: .app)
        XCTAssertNil(view.frameScreenRate)
        window.root.addSubview(view)
        XCTAssertNil(view.makeDisplayLink { _ in })
        window.frameScreen = host.frames
        XCTAssertEqual(view.frameScreenRate, 60)
        var ticks = 0
        let link = try XCTUnwrap(view.makeDisplayLink { _ in ticks += 1 })
        host.draw(2, at: 60)
        XCTAssertEqual(ticks, 2)
        link.invalidate()
    }
}
#endif
