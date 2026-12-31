import Foundation
import XCTest
@testable import LoomCore

final class LibraryStandardHelpersTests: XCTestCase {
    private let libs = LoomLibraries.standard

    func testRepeatedLibraryMergesKeepIndependentImplementations() {
        let common = LoomLibraries([LoomLibrary(name: "base", summary: "", functions: [LoomFunction("value", summary: "")])])
        common.implement("base.value") { _ in .int(7) }
        let library = LoomLibrary(name: "host", summary: "", functions: [LoomFunction("value", summary: "")])
        func merged(_ n: Int) -> LoomLibraries {
            let host = LoomLibraries([library])
            host.implement("host.value") { _ in .int(n) }
            return common.merged(with: host)
        }
        let a = merged(1), b = merged(2)
        XCTAssertEqual(a.callPure("base.value", []), .int(7))
        XCTAssertEqual(a.callPure("host.value", []), .int(1))
        XCTAssertEqual(b.callPure("host.value", []), .int(2))
        b.declare(LoomLibrary(name: "host", summary: "", functions: [LoomFunction("other", summary: "")]))
        XCTAssertNil(b.function("host.value"))
        XCTAssertNotNil(a.function("host.value"))
        XCTAssertNotNil(merged(3).function("host.value"))
    }

    func testSameLibraryNamesCheckTheCompleteDeclarationBeforeReusingTables() {
        let plain = LoomLibrary(name: "catalog", summary: "", functions: [LoomFunction("fetch", summary: "")])
        let changed = LoomLibrary(name: "catalog", summary: "", functions: [LoomFunction("fetch", kind: .async, summary: "")])
        let first = LoomLibraries([plain])
        let second = LoomLibraries([changed])
        XCTAssertNil(first.function("catalog.fetch", kind: .async))
        XCTAssertNotNil(second.function("catalog.fetch", kind: .async))
        XCTAssertNil(second.function("catalog.fetch", kind: .pure))
        XCTAssertNotNil(LoomLibraries([plain]).function("catalog.fetch", kind: .pure))
        let replaced = LoomLibraries([changed, plain])
        XCTAssertNil(replaced.function("catalog.fetch", kind: .async))
        XCTAssertNotNil(replaced.function("catalog.fetch", kind: .pure))
    }

    func testStandardLibraryDeclarationsMatchTheirLookups() {
        for library in libs.libraries.values {
            var names = Set<String>()
            for function in library.functions {
                let signature = "\(function.kind) \(function.name)"
                XCTAssertTrue(names.insert(signature).inserted, signature)
                XCTAssertEqual(libs.function(function.name, kind: function.kind), function, signature)
            }
        }
    }

    func testTheDeclarationsAreReadFromRust() throws {
        XCTAssertEqual(LoomStandardLibrary.all.map(\.name), ["audio", "effects", "events", "format", "g3d", "haptic", "journal", "motion", "p2d", "scroll", "text", "theme", "time"])
        XCTAssertEqual(LoomStandardLibrary.all.reduce(0) { $0 + $1.functions.count }, 163)
        XCTAssertTrue(LoomStandardLibrary.all.allSatisfy { !$0.summary.isEmpty && $0.functions.allSatisfy { !$0.summary.isEmpty } })
        let percent = LoomFunction("format.percent", ["fraction", "digits"], parameterTypes: ["number", "int"], optional: 1, returnType: "string?", example: "format.percent(0.256, 1)",
                                   summary: "A 0…1 fraction as a percentage: format.percent(0.256) is \"26%\", format.percent(0.256, 1) is \"25.6%\".")
        XCTAssertEqual(libs.function("format.percent"), percent)
        XCTAssertEqual(LoomStandardLibrary.format.functions.first { $0.name == "format.percent" }, percent)
        let kinds: [LoomFunction.Kind: [String]] = [.action: ["events.send", "audio.play", "haptic.tap"], .source: ["time.tick", "theme.key", "motion.reduced"], .async: ["time.sleep"], .pure: ["text.measure"]]
        for (kind, names) in kinds { for name in names { XCTAssertEqual(libs.function(name)?.kind, kind, name) } }
        XCTAssertTrue(LoomStandardLibrary.audio.functions.allSatisfy { $0.permission == "audio" && $0.access == .public })
        XCTAssertEqual(LoomDocumentScope.events, libs.libraries["events"])
    }

    func testAFunctionWithoutASwiftBodyIsAnsweredByRust() {
        let arguments: [String: [Value]] = [
            "format.bytes": [.int(1536)], "format.duration": [.int(65)], "format.percent": [.double(0.5)], "format.double": [.int(3)],
            "format.number": [.int(1536)], "format.dateTime": [.int(0)], "format.time": [.int(0)], "format.currency": [.int(5), .string("USD")],
            "format.languageName": [.string("de")], "format.regionName": [.string("DE")], "format.scriptName": [.string("Latn")],
            "time.dateParts": [.int(0)], "time.dayStart": [.int(2026), .int(12), .int(30)],
            "text.trimCharacters": [.string(" a ")], "text.find": [.string("ab"), .string("b")], "text.replacing": [.string("ab"), .string("b"), .string("c")],
            "text.double": [.string("1.5")], "text.digits": [.string("a1")], "text.number": [.string("a1")], "text.withoutEmoji": [.string("a")],
            "text.glyphCount": [.string("a")], "text.rightToLeft": [.string("a")],
            "motion.springRemaining": [.int(0), .int(21), .int(1)], "motion.springImpulse": [.double(0.1), .int(20), .double(0.5)],
            "motion.springSettle": [.int(300), .double(0.2), .int(21), .int(1)], "motion.ease": [.double(0.5), .string("linear")],
            "motion.springSamples": [.int(0), .int(1), .int(21), .int(1), .int(3), .int(1)],
        ]
        let answered = libs.libraries.values.flatMap(\.functions).filter(libs.isAnsweredByRust)
        XCTAssertGreaterThan(answered.count, 25)
        for function in answered where function.kind == .pure {
            XCTAssertFalse(libs.isUnimplemented(function.name), function.name)
            XCTAssertNotEqual(libs.callPure(function.name, arguments[function.name] ?? []), .null, function.name)
        }
        let own = LoomLibraries().merged(with: libs)
        own.implement("text.digits") { _ in .string("own") }
        XCTAssertEqual(own.callPure("text.digits", [.string("a1")]), .string("own"))
        XCTAssertEqual(own.callPure("text.number", [.string("a1")]), .int(1))
        XCTAssertEqual(LoomLibraries().callPure("text.digits", [.string("a1")]), .null)
    }

    func testNumbersAreGroupedLikeThoseOfTheSystem() {
        let expectedGrouping = NumberFormatter()
        expectedGrouping.locale = SystemLocale.numbers
        expectedGrouping.numberStyle = .decimal
        LoomFormatters.applyGrouping(to: expectedGrouping, locale: SystemLocale.numbers)
        for sample in [0.0, -1_234_567.0, 42.4, 42.5, -42.5, 987_654_321_012.0] {
            let expected = expectedGrouping.string(from: NSNumber(value: Int64(sample.rounded()))) ?? String(Int64(sample.rounded()))
            XCTAssertEqual(libs.callPure("format.number", [.double(sample)]), .string(expected))
        }
        XCTAssertEqual(libs.callPure("format.number", [.double(1e18)]), .null)
        XCTAssertEqual(libs.callPure("format.number", [.double(-1e18)]), .null)
        XCTAssertEqual(libs.callPure("format.number", [.double(.nan)]), .null)
    }

    func testFormatLanguageRegionAndScriptNamesFollowTheSystem() {
        let english = Locale(identifier: "en")
        let french = Locale(identifier: "fr")
        XCTAssertEqual(libs.callPure("format.languageName", [.string("de"), .string("en")]), english.localizedString(forLanguageCode: "de").map(Value.string) ?? .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string("de"), .string("fr")]), french.localizedString(forLanguageCode: "de").map(Value.string) ?? .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string("de")]), LoomEnvironmentDefaults.locale.localizedString(forLanguageCode: "de").map(Value.string) ?? .null)
        XCTAssertEqual(libs.callPure("format.regionName", [.string("US"), .string("en")]), .string("United States"))
        XCTAssertEqual(libs.callPure("format.regionName", [.string("419"), .string("en")]), english.localizedString(forRegionCode: "419").map(Value.string) ?? .null)
        XCTAssertEqual(libs.callPure("format.scriptName", [.string("Cyrl"), .string("en")]), .string("Cyrillic"))
        XCTAssertEqual(libs.callPure("format.scriptName", [.string("Latn"), .string("fr")]), french.localizedString(forScriptCode: "Latn").map(Value.string) ?? .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string("")]), .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.int(1)]), .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string("de"), .int(1)]), .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string("de"), .string("")]), .null)
        XCTAssertEqual(libs.callPure("format.languageName", [.string(String(repeating: "a", count: 33))]), .null)
        XCTAssertEqual(libs.callPure("format.scriptName", [.string("Zzzx"), .string("en")]), english.localizedString(forScriptCode: "Zzzx").map(Value.string) ?? .null)
    }

    func testTimeAndDateFormattingHelpersAndThreadSafety() {
        let ts = 1_700_000_000.0
        let utcParts = libs.callPure("time.dateParts", [.double(ts), .bool(true)])
        XCTAssertEqual(utcParts, .record([
            "year": .int(2023),
            "month": .int(11),
            "day": .int(14),
            "hour": .int(22),
            "minute": .int(13),
            "second": .int(20),
            "weekday": .int(3),
            "tzOffset": .int(0),
        ]))
        XCTAssertEqual(libs.callPure("time.dateParts", [.double(1e12), .bool(true)]), .null)
        XCTAssertEqual(libs.callPure("time.dateParts", [.double(.nan), .bool(true)]), .null)
        XCTAssertEqual(libs.callPure("time.tzOffset", [.double(ts)]), .int(TimeZone.current.secondsFromGMT(for: Date(timeIntervalSince1970: ts))))
        let calendar: Calendar = {
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = .current
            return calendar
        }()
        for (year, month, day) in [(2024, 2, 29), (2026, 3, 29), (1900, 1, 1), (4, 1, 1)] {
            let expected = calendar.date(from: DateComponents(year: year, month: month, day: day)).map { Value.int(Int(calendar.startOfDay(for: $0).timeIntervalSince1970)) }
            XCTAssertNotNil(expected)
            XCTAssertEqual(libs.callPure("time.dayStart", [.int(year), .int(month), .int(day)]), expected)
        }
        XCTAssertEqual(libs.callPure("time.dayStart", [.int(2026), .int(2), .int(29)]), .null)
        XCTAssertEqual(libs.callPure("time.dayStart", [.int(2026), .int(13), .int(1)]), .null)
        XCTAssertEqual(libs.callPure("time.dayStart", [.int(2026), .int(1)]), .null)

        let expectedDateTime = {
            let f = DateFormatter()
            f.locale = SystemLocale.dates
            f.timeZone = .autoupdatingCurrent
            f.doesRelativeDateFormatting = true
            f.dateStyle = .medium
            f.timeStyle = .short
            return LoomFormatters.spaced(f.string(from: Date(timeIntervalSince1970: ts)))
        }()
        let expectedTime = {
            let f = DateFormatter()
            f.locale = SystemLocale.dates
            f.timeZone = .autoupdatingCurrent
            f.dateStyle = .none
            f.timeStyle = .short
            return LoomFormatters.spaced(f.string(from: Date(timeIntervalSince1970: ts)))
        }()
        XCTAssertEqual(libs.callPure("format.dateTime", [.double(ts)]), .string(expectedDateTime))
        XCTAssertEqual(libs.callPure("format.time", [.double(ts)]), .string(expectedTime))
        XCTAssertEqual(libs.callPure("format.dateTime", [.double(1e12)]), .null)
        XCTAssertEqual(libs.callPure("format.time", [.null]), .null)

        let lock = NSLock()
        var mismatches = 0
        DispatchQueue.concurrentPerform(iterations: 6) { worker in
            for i in 0..<150 {
                let dt = self.libs.callPure("format.dateTime", [.double(ts)])
                let tm = self.libs.callPure("format.time", [.double(ts)])
                let num = self.libs.callPure("format.number", [.int(1000 + worker * 1000 + i)])
                let parts = self.libs.callPure("time.dateParts", [.double(ts), .bool(true)])
                if dt != .string(expectedDateTime) || tm != .string(expectedTime) || num.asString == nil || parts != utcParts {
                    lock.lock()
                    mismatches += 1
                    lock.unlock()
                }
            }
        }
        XCTAssertEqual(mismatches, 0)
    }

    func testDayStartsAreThoseOfTheCalendarAroundZoneChanges() throws {
        let previous = ProcessInfo.processInfo.environment["TZ"]
        func use(_ zone: String?) {
            if let zone { setenv("TZ", zone, 1) } else { unsetenv("TZ") }
            NSTimeZone.resetSystemTimeZone()
        }
        defer { use(previous) }
        func dayStart(_ year: Int, _ month: Int, _ day: Int) -> Value {
            libs.callPure("time.dayStart", [.int(year), .int(month), .int(day)])
        }
        let years: [String: [Int]] = [
            "UTC": [1, 4, 1500, 1581, 1582, 1583, 1700, 1900, 1969, 1970, 2000, 2023, 2024, 2100, 9999],
            "Europe/Berlin": [1582, 1893, 1945, 2026],
            "America/New_York": [1583, 1883, 2026, 9999],
            "Africa/Monrovia": [1919, 1972],
            "Africa/Cairo": [2010, 2014],
            "America/Havana": [2024],
            "America/Sao_Paulo": [2017],
            "Asia/Beirut": [2022],
            "Asia/Manila": [1844],
            "Australia/Lord_Howe": [2026],
            "Pacific/Apia": [1892, 2011],
            "Pacific/Kiritimati": [1994, 1995, 2026],
        ]
        for (name, years) in years {
            use(name)
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = try XCTUnwrap(TimeZone(identifier: name))
            var differences: [String] = []
            for year in years {
                for month in 1...12 {
                    for day in 1...31 {
                        let date = try XCTUnwrap(calendar.date(from: DateComponents(year: year, month: month, day: day)))
                        let expected: Value = calendar.component(.day, from: date) == day ? .int(Int(calendar.startOfDay(for: date).timeIntervalSince1970)) : .null
                        if dayStart(year, month, day) != expected { differences.append("\(year)-\(month)-\(day)") }
                    }
                }
            }
            XCTAssertEqual(differences, [], name)
        }
        for (year, month, day) in [(0, 1, 1), (10000, 1, 1), (2026, 0, 1), (2026, 13, 1), (2026, 1, 0), (2026, 1, 32)] {
            XCTAssertEqual(dayStart(year, month, day), .null)
        }
        use("America/Sao_Paulo")
        XCTAssertEqual(dayStart(2017, 10, 15), .int(1_508_036_400))
        use("America/Havana")
        XCTAssertEqual(dayStart(2024, 11, 3), .int(1_730_606_400))
        use("Pacific/Apia")
        XCTAssertEqual(dayStart(2011, 12, 30), .null)
        use("Asia/Tokyo")
        XCTAssertEqual(dayStart(2026, 1, 1), .int(1_767_193_200))
    }

    #if !canImport(Darwin)
    func testDateTimeNamesTheDaysAroundToday() throws {
        let zone = try XCTUnwrap(TimeZone(identifier: "America/New_York"))
        let now = Date(timeIntervalSince1970: 1_793_520_000)
        for (locale, expected) in [
            ("en_GB", ["30 Oct 2026 at 00:00", "Yesterday at 00:00", "Today at 00:00", "Tomorrow at 00:00", "3 Nov 2026 at 00:00"]),
            ("de_DE", ["Vorgestern, 00:00", "Gestern, 00:00", "Heute, 00:00", "Morgen, 00:00", "Übermorgen, 00:00"]),
            ("ja_JP", ["一昨日 0:00", "昨日 0:00", "今日 0:00", "明日 0:00", "明後日 0:00"]),
        ] {
            func formatter(_ time: DateFormatter.Style) -> DateFormatter {
                let f = DateFormatter()
                f.locale = Locale(identifier: locale)
                f.timeZone = zone
                f.dateStyle = .medium
                f.timeStyle = time
                return f
            }
            let full = formatter(.short), day = formatter(.none)
            let shown = [1_793_332_800, 1_793_419_200, 1_793_505_600, 1_793_595_600, 1_793_682_000].map { seconds -> String in
                let date = Date(timeIntervalSince1970: seconds)
                return LoomFormatters.namingNearDay(date, writtenAs: day.string(from: date), in: full.string(from: date), now: now, locale: full.locale, timeZone: zone)
            }
            XCTAssertEqual(shown, expected, locale)
        }
        let day = LoomFormatters.clockFormatter(includeDate: true)
        day.timeStyle = .none
        for (offset, isNamed) in [(0.0, true), (-86_400 * 10, false)] {
            let seconds = Date().timeIntervalSince1970 + offset
            let text = try XCTUnwrap(libs.callPure("format.dateTime", [.double(seconds)]).asString)
            XCTAssertEqual(text.contains(day.string(from: Date(timeIntervalSince1970: seconds))), !isNamed, text)
        }
    }

    func testDateTimeNamesTheDaysAroundAClockChangeThatSkipsMidnight() throws {
        for (name, month, day) in [("America/Nuuk", 3, 29), ("Africa/Cairo", 4, 24), ("Asia/Beirut", 3, 29), ("America/Havana", 3, 8), ("America/Santiago", 9, 6), ("Atlantic/Azores", 3, 29), ("Europe/Berlin", 3, 29)] {
            let zone = try XCTUnwrap(TimeZone(identifier: name))
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = zone
            let locale = Locale(identifier: "en_US")
            func text(_ date: Date, _ time: DateFormatter.Style) -> String {
                let f = DateFormatter()
                f.locale = locale
                f.timeZone = LoomFormatters.formatterZone(zone, at: date)
                f.dateStyle = .medium
                f.timeStyle = time
                return f.string(from: date)
            }
            func shown(_ offset: Int, now: Int) throws -> String {
                let date = try XCTUnwrap(calendar.date(from: DateComponents(year: 2026, month: month, day: day + offset, hour: 15)))
                let clock = try XCTUnwrap(calendar.date(from: DateComponents(year: 2026, month: month, day: day + now, hour: 18)))
                return LoomFormatters.namingNearDay(date, writtenAs: text(date, .none), in: text(date, .short), now: clock, locale: locale, timeZone: zone)
            }
            XCTAssertTrue(try shown(0, now: 0).hasPrefix("Today"), name)
            XCTAssertTrue(try shown(1, now: 0).hasPrefix("Tomorrow"), name)
            XCTAssertTrue(try shown(-1, now: 0).hasPrefix("Yesterday"), name)
            XCTAssertTrue(try shown(0, now: 1).hasPrefix("Yesterday"), name)
            XCTAssertTrue(try shown(1, now: 1).hasPrefix("Today"), name)
            XCTAssertFalse(try shown(3, now: 0).contains("day"), name)
        }
    }
    #endif
}
