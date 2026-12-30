import Foundation

public struct LoomTimeValue: Equatable {
    public var hours: Int
    public var minutes: Int
    public var seconds: Int?

    public init(hours: Int, minutes: Int, seconds: Int? = nil) {
        self.hours = hours
        self.minutes = minutes
        self.seconds = seconds
    }

    public init(_ value: Value) {
        let fields = try? LoomRecordFields(value)
        self.init(hours: fields?["hours"]?.asInt ?? 0, minutes: fields?["minutes"]?.asInt ?? 0, seconds: fields?["seconds"]?.asInt)
    }

    public var value: Value {
        .record(["hours": .int(hours), "minutes": .int(minutes), "seconds": seconds.map { .int($0) } ?? .null])
    }

    public var fields: [Int] { [hours, minutes] + (seconds.map { [$0] } ?? []) }

    public var digits: [String] { fields.map { $0 < 10 ? "0\($0)" : "\($0)" } }
}

public struct LoomTimePickerPalette<Color: Equatable>: Equatable {
    public let text, separator, accent, selected: Color

    public init(resolve: (ColorRef?, String) -> Color) {
        text = resolve(nil, "text")
        separator = resolve(nil, "secondary")
        accent = resolve(nil, "accent")
        selected = resolve(nil, "accentText")
    }
}
