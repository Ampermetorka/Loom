import XCTest
import LoomCompiler
@testable import LoomCore

final class FormatDatePatternTests: XCTestCase {
    private func evaluate(_ expression: String) throws -> Value? {
        let runtime = try loomRuntime("state output = nil\non run() { output = \(expression) }\nVStack {}")
        XCTAssertTrue(runtime.handle("run", []))
        return runtime.value(of: "output")
    }

    func testExactPatternsMatchDateFormatterAcrossLocalesAndZones() throws {
        let stamps = [0, 951_782_400, 1_709_251_200, 1_797_435_130, 1_830_279_600]
        for identifier in ["en", "ru", "de", "fa", "ja", "ar"] {
            for zone in ["UTC", "Asia/Dubai", "America/Los_Angeles"] {
                for pattern in ["dd MMMM yyyy", "dd MMMM", "d MMMM 'de' y", "EEEE, MMM d"] {
                    for stamp in stamps {
                        let formatter = DateFormatter()
                        formatter.locale = Locale(identifier: identifier)
                        formatter.timeZone = TimeZone(identifier: zone)
                        formatter.dateFormat = pattern
                        let expected = formatter.string(from: Date(timeIntervalSince1970: TimeInterval(stamp)))
                        XCTAssertEqual(try evaluate("formatDatePattern(\(stamp), \"\(pattern)\", \"\(identifier)\", \"\(zone)\")"), .string(expected), "\(identifier) \(zone) \(pattern) \(stamp)")
                    }
                }
            }
        }
    }

    func testCurrentCalendarFollowsTheSystemCalendar() throws {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en")
        formatter.calendar = Calendar.current
        formatter.timeZone = TimeZone(identifier: "UTC")
        formatter.dateFormat = "dd MMMM yyyy"
        let expected = formatter.string(from: Date(timeIntervalSince1970: 1_797_435_130))
        XCTAssertEqual(try evaluate("formatDatePattern(1797435130, \"dd MMMM yyyy\", \"en\", \"UTC\", \"current\")"), .string(expected))
    }
}
