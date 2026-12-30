import XCTest
@testable import LoomCore
import LoomCompiler

extension LoomTestPage {
    static func clock(_ source: String) throws -> LoomTestPage {
        let page = LoomTestPage(document: try LoomCompiler.compile(source, libraries: .standard, trust: .untrusted), libraries: .standard, trust: .untrusted)
        page.activateSources()
        return page
    }
    var isWaiting: Bool { pageSession?.due.isFinite == true }
}

final class TimeSourceTests: XCTestCase {
    func testMediaTimeUsesTheTraceClockInSeconds() throws {
        let before = Double(LoomTraceClock.uptimeNanoseconds()) / 1_000_000_000
        let now = try XCTUnwrap(LoomLibraries.standard.callPure("time.media", []).asDouble)
        XCTAssertGreaterThanOrEqual(now, before)
        XCTAssertLessThanOrEqual(now, Double(LoomTraceClock.uptimeNanoseconds()) / 1_000_000_000)
    }

    func testTickCountsToItsLimitAndStops() throws {
        let source = "import time\nstate t = -1 from time.tick(10, 3)\nstate now = 0 from time.now(1000, false)\nText(\"\\(t)\")"
        let doc = try LoomCompiler.compile(source, libraries: .standard, trust: .untrusted)
        var runtime: LoomRustSession? = LoomRustSession(document: doc, libraries: .standard, trust: .untrusted)
        runtime!.activateSources()
        XCTAssertEqual(runtime!.value(of: "t"), .int(0))
        XCTAssertTrue(runtime!.due.isFinite)
        let now = try XCTUnwrap(runtime!.value(of: "now")?.asDouble)
        XCTAssertEqual(now, Date().timeIntervalSince1970, accuracy: 2)
        let end = Date(timeIntervalSinceNow: 10)
        while runtime!.due.isFinite, Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
        XCTAssertEqual(runtime!.value(of: "t"), .int(3))
        XCTAssertEqual(runtime!.due, .infinity)
        weak let gone = runtime
        runtime = nil
        XCTAssertNil(gone)
    }

    func testAlignedClockFiresWhenTheSystemClockChangesUntilCancelled() throws {
        let page = try LoomTestPage.clock("import time\nstate now = 0 from time.now(3_600_000)\nstate changes = 0\non change(name) { if name == \"now\" { changes += 1 } }\nText(\"\\(now)\")")
        XCTAssertTrue(page.isWaiting)
        let start = try XCTUnwrap(page.value(of: "changes")?.asInt)
        NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil)
        XCTAssertEqual(page.value(of: "changes"), .int(start + 1))
        page.stopSources()
        XCTAssertFalse(page.isWaiting)
        NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil)
        XCTAssertEqual(page.value(of: "changes"), .int(start + 1))
        #if canImport(Darwin)
        XCTAssertEqual(LoomAlignedClock.clockDidChange, .NSSystemClockDidChange)
        #endif
    }

    func testTheDateOfThePageIsTheOneOfTheHost() throws {
        var date = 1000.25
        LoomStandardLibrary.wallTime = { date }
        defer { LoomStandardLibrary.wallTime = nil }
        let page = try LoomTestPage.clock("import time\nstate now = 0 from time.now(1000)\nText(\"\\(now)\")")
        XCTAssertEqual(page.value(of: "now"), .double(1000.25))
        date = 1000.75
        XCTAssertTrue(page.step(by: 0.5))
        XCTAssertEqual(page.value(of: "now"), .double(1000.25))
        date = 1001
        XCTAssertTrue(page.step(by: 0.25))
        XCTAssertEqual(page.value(of: "now"), .double(1001))
        date = 2000.5
        XCTAssertTrue(page.step(by: 0.001))
        XCTAssertEqual(page.value(of: "now"), .double(2000.5), "the date moved on without the page")
    }

    func testThePageRunsItsClocksUnlessTheAppHasItsOwn() throws {
        let libs = LoomLibraries.standard
        let source = "import time\nstate t = 5 from time.tick(40)\nstate now = 0 from time.now(1000, false)\nstate ms = 0 from time.frame()\nstate out = \"\"\non go() { out = str(await time.sleep(0)) }\nText(\"\\(t)\")"
        let document = try LoomCompiler.compile(source, libraries: libs, trust: .untrusted)
        func open(_ libraries: LoomLibraries) -> LoomRustSession? {
            let page = LoomHeadlessPage.open(document: document, libraries: libraries, trust: .untrusted)
            page?.activateSources()
            return page
        }
        let names = ["time.tick", "time.now", "time.frame", "time.sleep"]
        for name in names {
            XCTAssertTrue(libs.isAnsweredByRust(try XCTUnwrap(libs.function(name))), name)
            XCTAssertFalse(libs.isUnimplemented(name), name)
        }
        for name in names.dropLast() {
            XCTAssertNil(open(LoomDocumentScope().libraries(from: libs, grants: Set(names.filter { $0 != name }))), "\(name) is not granted")
        }
        let granted = try XCTUnwrap(open(LoomDocumentScope().libraries(from: libs, grants: Set(names))))
        XCTAssertEqual(granted.value(of: "t"), .int(0))
        XCTAssertEqual(granted.activeSubscriptions, 3)
        granted.stopSources()

        let own = LoomLibraries().merged(with: libs)
        own.implementSource("time.tick") { _, _, emit in emit(.string("own")); return {} }
        own.implementAsync("time.sleep") { _, call in call.reply(.string("own")) }
        XCTAssertEqual(names.map { own.isAnsweredByRust(own.function($0)!) }, [false, true, true, false])
        let page = try XCTUnwrap(open(own))
        XCTAssertEqual(page.value(of: "t"), .string("own"))
        XCTAssertTrue(page.handle("go"))
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
        XCTAssertEqual(page.value(of: "out"), .string("own"))
        page.stopSources()
    }

    private func session(_ source: String) throws -> LoomRustSession {
        let document = try LoomCompiler.compile("import time\n" + source, libraries: .standard, trust: .untrusted)
        let session = LoomRustSession(document: document, libraries: .standard, trust: .untrusted)
        session.activateSources()
        return session
    }

    func testAFrameClockThatTheAppTakesOverWhileThePageIsHiddenIsGone() throws {
        let page = try session("state ms = 0 from time.frame()\nText(\"\\(ms)\")")
        XCTAssertEqual(page.value(of: "ms"), .int(0))
        page.suspendSources()
        let own = LoomLibraries().merged(with: .standard)
        own.implementSource("time.frame") { _, _, emit in emit(.double(1.5)); return {} }
        page.libraries = own
        page.activateSources()
        XCTAssertEqual(page.value(of: "ms"), .double(1.5))
        page.stopSources()
    }

    func testAHiddenPageAndACancelledSleepWaitOnlyForWhatIsLeft() throws {
        let sleeping = try session("state t = 0 from time.tick(100)\non go() { let _ = await time.sleep(5000) }\nText(\"\\(t)\")")
        XCTAssertTrue(sleeping.handle("go"))
        XCTAssertLessThan(sleeping.due - sleeping.clock, 0.2)
        sleeping.suspendSources()
        XCTAssertGreaterThan(sleeping.due - sleeping.clock, 4)
        let clock = sleeping.clock
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.3))
        XCTAssertEqual(sleeping.clock, clock, "nothing wakes a hidden page for its tick")
        sleeping.cancelPendingAwaits()
        XCTAssertEqual(sleeping.due, .infinity)

        let ticking = try session("state t = 0 from time.tick(5000)\non go() { let _ = await time.sleep(100) }\nText(\"\\(t)\")")
        XCTAssertTrue(ticking.handle("go"))
        XCTAssertLessThan(ticking.due - ticking.clock, 0.2)
        ticking.cancelPendingAwaits()
        XCTAssertGreaterThan(ticking.due - ticking.clock, 4)
        ticking.stopSources()
        XCTAssertEqual(ticking.due, .infinity)
    }

    func testOnlyARunningWallClockWatchesTheClockOfTheSystem() throws {
        let page = try session("state on = false\nstate now = 0 from time.now(60000, on)\nstate t = 0 from time.tick(600000)\nText(\"\\(now) \\(t)\")")
        func watches(_ expected: Bool, _ step: String) {
            XCTAssertEqual(page.clockNotice != nil, expected, step)
            XCTAssertEqual(page.wallTimer != nil, expected, step)
        }
        watches(false, "paused, and the tick has a deadline")
        page.set("on", .bool(true))
        _ = page.flush()
        watches(true, "running")
        page.set("on", .bool(false))
        _ = page.flush()
        watches(false, "paused again")
        XCTAssertTrue(page.due.isFinite)
        page.set("on", .bool(true))
        _ = page.flush()
        page.suspendSources()
        watches(false, "hidden")
        page.activateSources()
        watches(true, "shown")
        let own = LoomLibraries().merged(with: .standard)
        own.implementSource("time.now") { _, _, emit in emit(.double(7)); return {} }
        page.libraries = own
        XCTAssertEqual(page.value(of: "now"), .double(7))
        watches(false, "the app has its own")
        page.stopSources()

        let same = try session("state on = true\nstate now = 0 from time.now(600000, on)\nstate t = 0 from time.tick(100)\nText(\"\\(now) \\(t)\")")
        let due = same.due
        XCTAssertNotNil(same.wallTimer)
        same.set("on", .bool(false))
        XCTAssertEqual(same.due, due)
        XCTAssertNil(same.wallTimer)
        same.stopSources()
    }

    func testVeryLongClockIntervalsDoNotTrap() throws {
        for call in ["time.tick(100000000000000)", "time.now(100000000000000)"] {
            let page = try session("state t = 0 from \(call)\nText(\"\\(t)\")")
            XCTAssertGreaterThan(page.due - page.clock, 7e9, call)
            XCTAssertEqual(page.wallTimer != nil, call.hasPrefix("time.now"), call)
            page.stopSources()
            XCTAssertEqual(page.due, .infinity, call)
        }
    }

    func testASleepIsAPendingAwaitUntilItsTime() throws {
        let page = try LoomTestPage.clock("import time\nstate out = \"\"\non go() { out = str(await time.sleep(200)) }\nText(out)")
        XCTAssertEqual(page.pendingAwaitCount, 0)
        XCTAssertTrue(page.handle("go"))
        XCTAssertEqual(page.pendingAwaitCount, 1)
        XCTAssertTrue(page.isWaiting)
        page.step(by: 0.19)
        XCTAssertEqual(page.value(of: "out"), .string(""))
        page.step(by: 0.02)
        XCTAssertEqual(page.value(of: "out"), .string("true"))
        XCTAssertEqual(page.pendingAwaitCount, 0)
        XCTAssertTrue(page.handle("go"))
        page.cancelPendingAwaits()
        XCTAssertEqual(page.pendingAwaitCount, 0)
        XCTAssertFalse(page.isWaiting)
    }
}

final class SourceRestartTests: XCTestCase {
    final class Probe {
        var subscribed: [[Value]] = []
        var cancelled = 0
        var calls: [LoomCall] = []
        var emitters: [(Value) -> Void] = []
    }

    func libraries(_ probe: Probe) -> LoomLibraries {
        let l = LoomLibraries([LoomLibrary(name: "probe", summary: "test", functions: [
            LoomFunction("watch", ["a", "b"], optional: 1, kind: .source, summary: "test source"),
        ])])
        l.implementSource("probe.watch") { [unowned probe] args, call, emit in
            probe.subscribed.append(args)
            probe.calls.append(call)
            probe.emitters.append(emit)
            emit(.int(args.first?.asInt ?? -1))
            return { [weak probe] in probe?.cancelled += 1 }
        }
        return l.merged(with: .standard)
    }

    func runtime(_ source: String, _ probe: Probe) throws -> LoomRustSession {
        let libs = libraries(probe)
        let doc = try LoomCompiler.compile(source, libraries: libs, trust: .untrusted)
        let r = LoomRustSession(document: doc, libraries: libs, trust: .untrusted)
        r.activateSources()
        _ = r.flush()
        return r
    }

    func testArgumentChangeResubscribesAndUnchangedDoesNot() throws {
        let probe = Probe()
        let r = try runtime("import probe\nstate run = 0\nstate n = 1\nstate other = 0\nstate v = 0 from probe.watch(run, n > 5)\nText(\"\\(v) \\(other)\")", probe)
        XCTAssertEqual(probe.subscribed, [[.int(0), .bool(false)]])
        XCTAssertEqual(r.value(of: "v"), .int(0))
        r.set("other", .int(7))
        _ = r.flush()
        r.set("n", .int(2))
        _ = r.flush()
        XCTAssertEqual(probe.subscribed.count, 1, "an unrelated slot or an argument whose value didn't change never resubscribes")
        XCTAssertEqual(probe.cancelled, 0)
        r.set("run", .int(1))
        _ = r.flush()
        XCTAssertEqual(probe.subscribed, [[.int(0), .bool(false)], [.int(1), .bool(false)]])
        XCTAssertEqual(probe.cancelled, 1)
        XCTAssertEqual(r.value(of: "v"), .int(1), "the new subscription's first value lands in the same flush")
        XCTAssertEqual(probe.calls.last?.previous, [.int(0), .bool(false)])
        XCTAssertEqual(probe.calls.last?.current, .int(0))
        r.set("n", .int(9))
        _ = r.flush()
        XCTAssertEqual(probe.subscribed.count, 3)
        XCTAssertEqual(probe.cancelled, 2)
        XCTAssertEqual(r.activeSubscriptions, 1)
        r.stopSources()
        XCTAssertEqual(probe.cancelled, 3)
        XCTAssertEqual(r.activeSubscriptions, 0)
    }

    func testConstantArgumentsNeverRecheck() throws {
        let probe = Probe()
        let r = try runtime("import probe\nstate x = 0\nstate v = 0 from probe.watch(3)\nText(\"\\(v) \\(x)\")", probe)
        let evaluations = r.stats.evaluations
        for i in 1...50 {
            r.set("x", .int(i))
            _ = r.flush()
        }
        XCTAssertEqual(probe.subscribed.count, 1)
        XCTAssertEqual(r.stats.evaluations - evaluations, 50, "only the Text re-evaluates; source arguments without slots are never re-read")
    }

    func testResubscribedRuntimeIsReleased() throws {
        let probe = Probe()
        var r: LoomRustSession? = try runtime("import probe\nimport time\nstate run = 0\nstate v = 0 from probe.watch(run)\nstate t = 0 from time.tick(33, 0, run)\nText(\"\\(v) \\(t)\")", probe)
        for i in 1...5 {
            r!.set("run", .int(i))
            _ = r!.flush()
        }
        XCTAssertEqual(probe.subscribed.count, 6)
        XCTAssertEqual(probe.cancelled, 5)
        weak let gone = r
        r = nil
        XCTAssertNil(gone)
        XCTAssertEqual(probe.cancelled, 6)
        probe.emitters.forEach { $0(.int(42)) }
    }

    func testTickRestartsPausesAndResumes() throws {
        let r = try LoomTestPage.clock("import time\nstate run = 0\nstate on = true\nstate t = 0 from time.tick(33, 0, run, on)\nText(\"\\(t)\")")
        for _ in 0..<3 { r.step(by: 0.034) }
        let ran = try XCTUnwrap(r.value(of: "t")?.asInt)
        XCTAssertGreaterThan(ran, 2)
        r.set("on", .bool(false))
        let paused = try XCTUnwrap(r.value(of: "t")?.asInt)
        XCTAssertGreaterThanOrEqual(paused, ran)
        XCTAssertFalse(r.isWaiting, "a paused tick has no timer")
        r.step(by: 0.034)
        XCTAssertEqual(r.value(of: "t"), .int(paused), "a paused tick has no timer")
        r.set("on", .bool(true))
        XCTAssertEqual(r.value(of: "t"), .int(paused), "resuming continues from the current count")
        r.step(by: 0.034)
        XCTAssertGreaterThan(r.value(of: "t")?.asInt ?? 0, paused)
        r.set("run", .int(1))
        XCTAssertEqual(r.value(of: "t"), .int(0), "a new restart value starts again from 0")
        r.set("on", .bool(false))
        r.set("run", .int(2))
        XCTAssertEqual(r.value(of: "t"), .int(0))
        r.set("on", .bool(true))
        XCTAssertTrue(r.isWaiting)
        r.stopSources()
        XCTAssertFalse(r.isWaiting)
    }

    final class FrameHost: LoomRuntimeDelegate, LoomFrameDriver {
        var ticks: [(Double) -> Void] = []
        var maxFps: [Double] = []
        var cancelled = 0
        func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [Value]) {}
        func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) {}
        func loomFrames(maxFps: Double, _ tick: @escaping (Double) -> Void) -> () -> Void {
            self.maxFps.append(maxFps)
            ticks.append(tick)
            return { [weak self] in self?.cancelled += 1 }
        }
    }

    func testFrameSourceCountsVisibleTimeFromItsDriver() throws {
        let doc = try LoomCompiler.compile("import time\nstate run = 0\nstate on = true\nstate ms = 0 from time.frame(60, run, on)\nText(\"\\(ms)\")", libraries: .standard, trust: .untrusted)
        let host = FrameHost()
        let r = LoomRustSession(document: doc, libraries: .standard, trust: .untrusted)
        r.delegate = host
        r.activateSources()
        XCTAssertEqual(host.maxFps, [60])
        host.ticks[0](0)
        host.ticks[0](1.0 / 60)
        host.ticks[0](1.0 / 60)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(33))
        host.ticks[0](5)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(283), "a long gap counts as at most 250 ms")
        r.set("on", .bool(false))
        _ = r.flush()
        XCTAssertEqual(host.cancelled, 1)
        XCTAssertEqual(host.ticks.count, 1, "paused: no frame subscription")
        r.set("on", .bool(true))
        _ = r.flush()
        host.ticks[1](0.1)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(383))
        r.set("run", .int(1))
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(0))
        XCTAssertEqual(host.cancelled, 2)
        r.stopSources()
        XCTAssertEqual(host.cancelled, 3)
    }

    func testExactFrameSourceKeepsFractionalMilliseconds() throws {
        let doc = try LoomCompiler.compile("import time\nstate ms = 0 from time.frame(0, 0, true, true)\nText(\"\\(ms)\")", libraries: .standard, trust: .untrusted)
        let host = FrameHost()
        let r = LoomRustSession(document: doc, libraries: .standard, trust: .untrusted)
        r.delegate = host
        r.activateSources()
        host.ticks[0](1.0 / 120)
        host.ticks[0](1.0 / 120)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms")?.asDouble ?? 0, 2000.0 / 120, accuracy: 1e-9)
        r.stopSources()
    }

    func testFrameSourceWithoutDriverStaysIdle() throws {
        let doc = try LoomCompiler.compile("import time\nstate ms = 5 from time.frame()\nText(\"\\(ms)\")", libraries: .standard, trust: .untrusted)
        let r = LoomRustSession(document: doc, libraries: .standard, trust: .untrusted)
        r.activateSources()
        XCTAssertEqual(r.value(of: "ms"), .int(0))
        r.stopSources()
    }

    func testFrameSourceResumeClampsLargeAndNonFiniteElapsedValues() throws {
        let doc = try LoomCompiler.compile("""
        import time
        state on = true
        state ms = 0 from time.frame(60, 0, on)
        on bump() { ms = pow(10, 20); on = false }
        on inf() { ms = pow(10, 308) * 2; on = false }
        on resume() { on = true }
        Text("\\(ms)")
        """, libraries: .standard, trust: .untrusted)
        let host = FrameHost()
        let r = LoomRustSession(document: doc, libraries: .standard, trust: .untrusted)
        r.delegate = host
        r.activateSources()
        XCTAssertTrue(r.handle("bump"))
        _ = r.flush()
        XCTAssertTrue(r.handle("resume"))
        _ = r.flush()
        host.ticks.last?(1.0 / 60)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(Int.max))

        XCTAssertTrue(r.handle("inf"))
        _ = r.flush()
        XCTAssertTrue(r.handle("resume"))
        _ = r.flush()
        host.ticks.last?(0.05)
        _ = r.flush()
        XCTAssertEqual(r.value(of: "ms"), .int(50))
        r.stopSources()
    }

    func testTickSourceResumeAtIntMaxStopsWithoutOverflowing() throws {
        let r = try LoomTestPage.clock("""
        import time
        state on = true
        state t = 0 from time.tick(33, 0, 0, on)
        on bumpMax() { t = parseInt("9223372036854775807"); on = false }
        on bumpNearMax() { t = parseInt("9223372036854775806"); on = false }
        on resume() { on = true }
        Text("\\(t)")
        """)
        for bump in ["bumpMax", "bumpNearMax"] {
            XCTAssertTrue(r.handle(bump))
            XCTAssertTrue(r.handle("resume"))
            r.step(by: 0.034)
            XCTAssertEqual(r.value(of: "t"), .int(Int.max), bump)
            XCTAssertFalse(r.isWaiting, bump)
        }
    }
}
