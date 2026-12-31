#if os(Windows)
@testable import LoomDesktop
@testable import LoomRenderer
import Foundation
import LoomCompiler
import LoomCore
import ucrt
import XCTest

final class SystemTimeZoneTests: XCTestCase {
    #if LOOM_PLATFORM_SERVICES
    func testTheGivenZoneSurvivesACacheResetAndARegionNotice() throws {
        try XCTSkipIf(ProcessInfo.processInfo.environment["TZ"] != nil)
        defer {
            _ = _putenv_s("TZ", "")
            SystemTimeZone.use()
        }
        for (given, used) in [("Asia/Kolkata", "Asia/Calcutta"), ("Europe/Berlin", "Europe/Berlin"), ("Asia/Tokyo", "Asia/Tokyo"), ("Europe/Kyiv", "Europe/Kiev")] {
            XCTAssertEqual(_putenv_s("TZ", given), 0)
            SystemTimeZone.use()
            XCTAssertEqual([TimeZone.current.identifier, NSTimeZone.default.identifier], [used, used])
            XCTAssertEqual(_putenv_s("TZ", "GMT"), 0)
            NSTimeZone.resetSystemTimeZone()
            NotificationCenter.default.post(name: NSLocale.currentLocaleDidChangeNotification, object: nil)
            let midnight = Calendar.current.startOfDay(for: Date(timeIntervalSince1970: 1_798_718_640))
            XCTAssertEqual(LoomEnvironmentDefaults.timeZone.identifier, used)
            XCTAssertEqual(LoomLibraries.standard.callPure("time.dayStart", [2026, 12, 31]), .int(Int(midnight.timeIntervalSince1970)))
        }
    }
    #endif

    func testTimesFollowTheClockOfWindows() throws {
        try XCTSkipIf(ProcessInfo.processInfo.environment["TZ"] != nil)
        SystemTimeZone.use()
        defer { NSTimeZone.resetSystemTimeZone() }
        var now = time_t(Date().timeIntervalSince1970), local = tm()
        XCTAssertEqual(_localtime64_s(&local, &now), 0)
        let date = Date(timeIntervalSince1970: TimeInterval(now)), clock = String(format: "%02d:%02d", local.tm_hour, local.tm_min)
        XCTAssertEqual(TimeZone.current.secondsFromGMT(for: date), Int(_mkgmtime64(&local) - now))
        XCTAssertEqual(LoomEnvironmentDefaults.timeZone, .current)
        XCTAssertNil(ProcessInfo.processInfo.environment["TZ"])
        let size = CGSize(width: 200, height: 100)
        let screen = try Screen(document: LoomCompiler.compile("""
        import time
        VStack {
            Text("\\(time.dateParts(\(now)).hour)")
            Text(formatDate(\(now), "HH:mm"))
        }
        """), title: "", size: size, state: [:])
        screen.frame(size, scale: 1, time: 0)
        XCTAssertEqual(screen.accessNodes().map(\.label), ["\(local.tm_hour)", clock])
    }
}
#endif
