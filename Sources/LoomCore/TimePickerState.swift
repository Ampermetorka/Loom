import CLoomBridge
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

public struct LoomTimePickerLayout: Equatable {
    public let fields, separators: [CGRect]

    private static let metrics = loom_time_metrics()
    public static let fontSize = metrics.fontSize, weight = metrics.weight, radius = metrics.radius
    public static let padding = CGSize(width: metrics.paddingX, height: metrics.paddingY)

    public init?(size: CGSize, fields sizes: [CGSize], separator: CGSize) {
        guard sizes.count >= 2 else { return nil }
        func point(_ s: CGSize) -> LoomVectorPoint { .init(x: s.width, y: s.height) }
        func rect(_ f: LoomControlRect) -> CGRect { CGRect(x: f.x, y: f.y, width: f.width, height: f.height) }
        func layout(_ last: CGSize) -> LoomTimeFrames {
            loom_time_frames(point(size), point(separator), point(sizes[0]), point(sizes[1]), point(last), sizes.count > 2)
        }
        let f = layout(sizes.count > 2 ? sizes[2] : .zero)
        var frames = sizes.count > 2 ? [rect(f.hours), rect(f.minutes), rect(f.seconds)] : [rect(f.hours), rect(f.minutes)]
        for extra in sizes.dropFirst(3) { frames.append(rect(layout(extra).seconds)) }
        fields = frames
        separators = [rect(f.separators.first), rect(f.separators.second)]
    }
}
