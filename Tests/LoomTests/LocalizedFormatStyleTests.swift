import Foundation
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class LocalizedFormatStyleTests: XCTestCase {
    private final class LocaleEnvironment: LoomEnvironment {
        let loomLocale: Locale
        let loomTimeZone = TimeZone(secondsFromGMT: 0) ?? .current

        init(_ identifier: String) {
            loomLocale = Locale(identifier: identifier)
        }

        func localized(_ key: String) -> String { key }
    }

    private func eval(_ expression: String, env: LoomEnvironment) throws -> Value {
        let doc = try LoomCompiler.compile("state out = nil\non run { out = \(expression) }\nText(\"\")")
        let runtime = LoomTestPage(document: doc, environment: env)
        _ = runtime.handle("run")
        return runtime.value(of: "out") ?? .null
    }

    #if canImport(Darwin)
    private func expected(_ seconds: Int, locale: String) -> String? {
        let formatter = DateComponentsFormatter()
        var calendar = Calendar.current
        calendar.locale = Locale(identifier: locale)
        formatter.calendar = calendar
        formatter.allowedUnits = seconds >= 3600 ? [.hour, .minute, .second] : [.minute, .second]
        formatter.unitsStyle = .full
        return formatter.string(from: TimeInterval(seconds))
    }

    func testFullDurationSpellsUnitsOutInTheLocale() throws {
        for locale in ["en_US", "ru_RU", "de_DE", "ja_JP"] {
            let env = LocaleEnvironment(locale)
            for seconds in [1, 59, 60, 65, 3599, 3600, 3601, 3661, 7325, 90061] {
                XCTAssertEqual(try eval("formatDuration(\(seconds), \"full\")", env: env).asString, expected(seconds, locale: locale), "\(locale) \(seconds)")
            }
        }
        XCTAssertEqual(try eval("formatDuration(65, \"full\")", env: LocaleEnvironment("en_US")).asString, "1 minute, 5 seconds")
    }
    #endif

    func testDateTimeSecondsMatchesMediumDateAndMediumTimeInEachLocale() throws {
        for locale in ["en_US", "ru_RU", "de_DE", "ja_JP", "ar_EG"] {
            for zone in [0, 4 * 3600, -7 * 3600] {
                let env = ZonedEnvironment(locale, zone: zone)
                let formatter = referenceFormatter(locale, env.loomTimeZone, date: .medium, time: .medium)
                for timestamp in [1_700_000_000, 1_791_626_405, 946_684_799] {
                    XCTAssertEqual(try eval("formatDate(\(timestamp), \"dateTimeSeconds\")", env: env).asString,
                                   formatter.string(from: Date(timeIntervalSince1970: TimeInterval(timestamp))), "\(locale) \(zone) \(timestamp)")
                }
            }
        }
    }

    private final class ZonedEnvironment: LoomEnvironment {
        let loomLocale: Locale
        let loomTimeZone: TimeZone

        init(_ identifier: String, zone: Int) {
            loomLocale = Locale(identifier: identifier)
            loomTimeZone = TimeZone(secondsFromGMT: zone) ?? .current
        }

        func localized(_ key: String) -> String { key }
    }
}
