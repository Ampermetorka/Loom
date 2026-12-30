import Foundation

public enum LoomJSON {
    static let byteLimit = 65_536
    static let depthLimit = 24
    static let nodeLimit = 8_192

    package static func parse(_ text: String) -> Value? {
        guard text.utf8.count <= byteLimit else { return nil }
        var reader = LoomJSONReader(Array(text.utf8), nodes: nodeLimit)
        return reader.read(depth: depthLimit)
    }

    public static func decodeUTF8(_ bytes: Data, maxBytes: Int, maxNodes: Int, maxDepth: Int = 24, uniqueKeys: Bool = false, strict: Bool = false) -> Value? {
        guard bytes.count <= maxBytes, (1...2_000_000).contains(maxNodes), (1...48).contains(maxDepth) else { return nil }
        var reader = LoomJSONReader([UInt8](bytes), nodes: maxNodes, uniqueKeys: uniqueKeys || strict, strict: strict)
        return reader.read(depth: maxDepth)
    }

    package static func fixtureReply(_ value: Value) -> [UInt8]? {
        var budget = LoomJSONBudget(bytes: byteLimit, nodes: nodeLimit)
        return budget.admits(value, depth: depthLimit) ? LoomRustPacket(value).bytes : nil
    }

    public static func boundedObject(_ value: Value) -> Any? {
        var budget = LoomJSONBudget(bytes: 256 * 1024, nodes: 32768)
        return budget.admits(value, depth: depthLimit) ? object(value) : nil
    }

    private static func object(_ value: Value) -> Any {
        switch value {
        case .null, .spans: return NSNull()
        case let .bool(value): return value
        case let .int(value): return value
        case let .double(value): return value
        case let .string(value): return value
        case let .list(items): return items.map(object)
        case let .record(fields):
            var result: [String: Any] = [:]
            for (key, item) in fields { result[key] = object(item) }
            return result
        }
    }
}

struct LoomJSONBudget {
    private var nodes: Int
    private var remaining: Int

    init(bytes: Int, nodes: Int) {
        remaining = bytes
        self.nodes = nodes
    }

    mutating func admits(_ value: Value, depth: Int) -> Bool {
        guard depth >= 0, nodes > 0, remaining > 0 else { return false }
        nodes -= 1
        remaining -= 1
        switch value {
        case .null, .bool, .int: return true
        case let .double(value): return value.isFinite
        case let .string(value):
            remaining -= value.utf8.count
            return remaining >= 0
        case let .list(items):
            guard depth > 0, items.count <= nodes else { return false }
            for item in items {
                guard admits(item, depth: depth - 1) else { return false }
            }
            return true
        case let .record(record):
            guard depth > 0, record.count <= nodes else { return false }
            for (key, item) in record {
                remaining -= key.utf8.count
                guard admits(item, depth: depth - 1) else { return false }
            }
            return true
        case .spans: return false
        }
    }
}

package enum LoomDate {
    static let firstSecond: Double = -62_135_596_800
    static let lastSecond: Double = 253_402_300_799.999
    static let utc = TimeZone(secondsFromGMT: 0) ?? .current

    static func instant(_ value: Value) -> Date? {
        guard case let .record(record) = value, record.count == 1, let timestamp = record["seconds"] else { return nil }
        let seconds: Double
        switch timestamp {
        case let .int(value): seconds = Double(value)
        case let .double(value): seconds = value
        default: return nil
        }
        guard seconds >= firstSecond, seconds <= lastSecond else { return nil }
        return Date(timeIntervalSince1970: seconds)
    }

    static func zone(_ value: Value) -> TimeZone? {
        if value.isNull { return utc }
        guard let name = value.asString, name.utf8.count <= 64,
              name.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) || (48...57).contains($0) || [43, 45, 47, 95].contains($0) }) else { return nil }
        guard let zone = TimeZone(identifier: name), abs(zone.secondsFromGMT()) < 54_000 else { return nil }
        return zone
    }

    private static let commonYearMonthOffsets = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365]

    private static func leapYears(before year: Int) -> Int {
        let last = year - 1
        return last / 4 - last / 100 + last / 400
    }

    private static func isLeap(_ year: Int) -> Bool {
        year.isMultiple(of: 4) && (!year.isMultiple(of: 100) || year.isMultiple(of: 400))
    }

    private static func daysBefore(year: Int) -> Int {
        (year - 1970) * 365 + leapYears(before: year) - leapYears(before: 1970)
    }

    private static func daysBefore(month: Int, leap: Bool) -> Int {
        commonYearMonthOffsets[month - 1] + (leap && month > 2 ? 1 : 0)
    }

    struct Parts {
        let year, month, day, dayOfYear, hour, minute, second, weekday, offset: Int
    }

    private static let firstSecondOf1583: Double = -12_212_553_600

    static func parts(_ date: Date, offset: Int) -> Parts? {
        let local = date.timeIntervalSinceReferenceDate.rounded(.down) + Date.timeIntervalBetween1970AndReferenceDate + Double(offset)
        guard local >= firstSecondOf1583, local <= lastSecond + 86_400 else { return nil }
        let days = Int((local / 86_400).rounded(.down))
        let second = Int(local) - days * 86_400
        var year = 1970 + Int((Double(days) / 365.2425).rounded(.down))
        if days < daysBefore(year: year) { year -= 1 } else if days >= daysBefore(year: year + 1) { year += 1 }
        let leap = isLeap(year)
        let dayOfYear = days - daysBefore(year: year) + 1
        let month = (1...12).last { daysBefore(month: $0, leap: leap) < dayOfYear } ?? 1
        return Parts(year: year, month: month, day: dayOfYear - daysBefore(month: month, leap: leap), dayOfYear: dayOfYear,
                     hour: second / 3600, minute: second / 60 % 60, second: second % 60, weekday: ((days + 4) % 7 + 7) % 7 + 1, offset: offset)
    }

    static func gregorianDays(year: Int, month: Int, day: Int) -> Int? {
        let leap = isLeap(year), before = daysBefore(month: month, leap: leap)
        guard day <= daysBefore(month: month + 1, leap: leap) - before else { return nil }
        return daysBefore(year: year) + before + day - 1
    }

    static func format(_ date: Date, in zone: TimeZone) -> Value {
        let fractional = date.timeIntervalSince1970.rounded(.towardZero) != date.timeIntervalSince1970
        return .string(LoomFormatters.formatISO8601(date, in: zone, fractionalSeconds: fractional))
    }
}
