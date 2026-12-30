import CLoomBridge
import Foundation

public enum ChartType: String, Hashable {
    case line
    case area
    case stackedArea
    case bars
    case stackedBars
    case percent
    case step
    case pie

    public static func parse(_ raw: String) -> ChartType {
        switch raw {
        case "line", "lines", "twoAxis", "two_axis": return .line
        case "area", "filled", "lineArea": return .area
        case "stackedArea", "stacked_area": return .stackedArea
        case "bars", "groupedBars", "grouped_bars": return .bars
        case "stackedBars", "stacked_bars", "bar": return .stackedBars
        case "percent", "percentArea", "percent_area": return .percent
        case "step", "stepBars", "step_bars", "hourlyStep", "twoAxisStep": return .step
        case "pie": return .pie
        default: return .line
        }
    }
}

public enum ChartXFormat: String, Hashable {
    case auto
    case day
    case hour
    case minutes5
    case timeOfDay

    public static func parse(_ raw: String) -> ChartXFormat {
        switch raw {
        case "day", "daily", "date": return .day
        case "hour", "hourly": return .hour
        case "minutes5", "min5", "5min": return .minutes5
        case "timeOfDay", "hourOfDay", "hours": return .timeOfDay
        default: return .auto
        }
    }
}

public struct ChartOptions: Hashable {
    public var dualAxis: Bool = false
    public var xFormat: ChartXFormat = .auto
    public var currency: String = ""
    public var rate: Double = 0
    public var zoomToPie: Bool = false
    public var title: String = ""
    public var loading: Bool = false
    public var error: String = ""
    public var minRange: Double = 0.05

    public init() {}

    public static func parse(_ v: Value) -> ChartOptions {
        guard case let .record(r) = v else { return ChartOptions() }
        var out = r["_base"].map(ChartOptions.parse) ?? ChartOptions()
        if let x = r["dualAxis"] { out.dualAxis = x.isTruthy }
        if let x = r["xFormat"]?.asString { out.xFormat = ChartXFormat.parse(x) }
        if let x = r["currency"]?.asString { out.currency = x }
        if let x = r["rate"]?.asDouble, x.isFinite { out.rate = x }
        if let x = r["zoomToPie"] { out.zoomToPie = x.isTruthy }
        if let x = r["title"]?.asString { out.title = x }
        if let x = r["loading"] { out.loading = x.isTruthy }
        if let x = r["error"]?.asString { out.error = x }
        if let x = r["minRange"]?.asDouble, x.isFinite { out.minRange = max(0.005, min(1, x)) }
        return out
    }
}

public enum ChartRange {
    public static func parse(_ v: Value, minRange: Double = 0.005) -> ClosedRange<Double> {
        var lo = 0.0
        var hi = 1.0
        switch v {
        case let .list(items) where items.count >= 2:
            lo = items[0].asDouble ?? 0
            hi = items[1].asDouble ?? 1
        case let .record(r):
            lo = (r["lower"] ?? r["min"] ?? r["start"])?.asDouble ?? 0
            hi = (r["upper"] ?? r["max"] ?? r["end"])?.asDouble ?? 1
        default:
            return 0.0...1.0
        }
        let range = loom_charts_range(lo, hi, minRange)
        return range.x...range.y
    }
}
