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
