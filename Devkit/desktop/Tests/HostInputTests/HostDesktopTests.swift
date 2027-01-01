#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import class LoomCore.LoomAlignedClock
import PlatformServices
import XCTest
@testable import HostInput

final class HostDesktopTests: XCTestCase {
    private func settle() {
        let settled = expectation(description: "settled")
        DispatchQueue.main.async { settled.fulfill() }
        wait(for: [settled], timeout: 5)
    }

    #if os(Linux) || os(Windows)
    func testSessionEventsArriveInOrderOnTheMainThreadAndOnlyThenTheComputerSleeps() {
        var steps: [String] = []
        let session = HostSession { steps.append("sleep \($0)") }
        session.receive(1, lock: -1, delay: 7)
        XCTAssertEqual(steps, ["sleep 7"])
        XCTAssertNil(session.isScreenLocked)
        let observations = PlatformWorkspaceEvent.allCases.map { event in
            session.observe(event) {
                XCTAssertTrue(Thread.isMainThread)
                steps.append("\(event)")
            }
        }
        steps = []
        for (events, lock) in [(1, 0), (2 | 4, 0), (8, 0), (16 | 128, 1), (32 | 64, 0)] as [(UInt32, Int32)] {
            session.receive(events, lock: lock, delay: events == 1 ? 8 : 0)
            XCTAssertEqual(session.isScreenLocked, lock == 1)
        }
        XCTAssertEqual(steps, [])
        settle()
        XCTAssertEqual(steps.filter { $0 != "sleep 0" }, [
            "willSleep", "sleep 8", "didWake", "screensDidSleep", "screensDidWake", "screenDidLock", "sessionDidResignActive", "screenDidUnlock", "sessionDidBecomeActive",
        ])
        steps = []
        session.receive(16 | 128, lock: 1, delay: 0)
        observations.forEach { $0.cancel() }
        settle()
        XCTAssertEqual(steps, ["sleep 0"])
    }

    func testAWakeReadsTheClockFirst() {
        var steps: [String] = []
        let session = HostSession()
        let clock = NotificationCenter.default.addObserver(forName: LoomAlignedClock.clockDidChange, object: nil, queue: nil) { _ in steps.append("clock") }
        defer { NotificationCenter.default.removeObserver(clock) }
        let wake = session.observe(.didWake) { steps.append("wake") }
        session.receive(2 | 256, lock: -1, delay: 0)
        session.receive(256, lock: -1, delay: 0)
        settle()
        XCTAssertEqual(steps, ["clock", "wake", "clock"])
        wake.cancel()
    }
    #endif

    func testColorsAndDisplayOptionsReachTheirOwnObservers() throws {
        let appearance = HostAppearance()
        let accessibility = HostAccessibility(appearance: appearance)
        XCTAssertEqual(appearance.effectiveAppearance, .light)
        XCTAssertNil(appearance.platformAccentColor)
        var calls: [String] = []
        let looks = appearance.observeAppearance { calls.append("appearance") }
        let displays = accessibility.observeDisplayOptions { calls.append("display") }
        let dark = LoomAppearance(red: 1, green: 0.5, blue: 0.25, alpha: 1, dark: true, reduced_motion: false, reduced_transparency: false)
        appearance.receive(dark, look: true, display: false)
        XCTAssertEqual(calls, [])
        settle()
        XCTAssertEqual(calls, ["appearance"])
        XCTAssertEqual(appearance.effectiveAppearance, .dark)
        let accent = try XCTUnwrap(appearance.platformAccentColor)
        XCTAssertEqual([accent.red, accent.green, accent.blue, accent.alpha], [1, 0.5, 0.25, 1])
        XCTAssertFalse(accessibility.reduceMotion || accessibility.reduceTransparency)

        var still = dark
        (still.reduced_motion, still.reduced_transparency) = (true, true)
        appearance.receive(still, look: false, display: true)
        settle()
        XCTAssertEqual(calls, ["appearance", "display"])
        XCTAssertTrue(accessibility.reduceMotion && accessibility.reduceTransparency)
        looks.cancel()
        displays.cancel()
        appearance.receive(LoomAppearance(), look: true, display: true)
        settle()
        XCTAssertEqual(calls.count, 2)
    }

    func testOnlyARunningScreenReaderHearsCleanAnnouncements() {
        var spoken: [String] = [], changes = 0
        let before = HostAccessibility.speak
        HostAccessibility.speak = { spoken.append($0) }
        defer { HostAccessibility.speak = before }
        let accessibility = HostAccessibility(appearance: HostAppearance())
        let observation = accessibility.observeAssistiveTechnology { changes += 1 }
        XCTAssertFalse(accessibility.voiceOverEnabled || accessibility.switchControlEnabled)
        accessibility.announce("Ignored while inactive")
        accessibility.receive(isReading: true)
        XCTAssertTrue(accessibility.voiceOverEnabled)
        let family = "👨‍👩‍👧", long = String(repeating: "a", count: 1020)
        for text in ["   ", "  Hello\0 world \n", "\0", long + "\u{e9}\u{e9}" + family + "b", long + "abcde"] { accessibility.announce(text) }
        settle()
        XCTAssertEqual(spoken, ["Hello world", long + "\u{e9}\u{e9}", long + "abcd"])
        XCTAssertEqual(changes, 1)
        accessibility.receive(isReading: false)
        accessibility.announce("Ignored again")
        settle()
        XCTAssertEqual([spoken.count, changes], [3, 2])
        observation.cancel()
    }

    func testTheCaretBlinksAtTheTimeOfTheSystem() {
        XCTAssertEqual([0, .max, 500, 1200].map(HostAccessibility.blinkInterval), [nil, 0, 0.5, 1.2])
        #if os(Windows)
        XCTAssertNotNil(HostAccessibility(appearance: HostAppearance()).caretBlinkInterval)
        #endif
    }
}
#endif
