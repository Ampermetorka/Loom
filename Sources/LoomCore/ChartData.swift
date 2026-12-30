public struct ChartSeries: Equatable {
    public let id: String
    public let name: String

    public init(id: String, name: String) {
        self.id = id
        self.name = name
    }
}

public struct ChartData: Equatable {
    static let seriesLimit = 256
    public let series: [ChartSeries]

    public static func parse(x _: Value, series seriesValue: Value, includeValues _: Bool) -> ChartData {
        let items = (seriesValue.asList ?? []).prefix(seriesLimit)
        return ChartData(series: items.enumerated().compactMap { index, item in
            guard case let .record(rec) = item else { return nil }
            let id = rec["id"]?.asString ?? "y\(index)"
            return ChartSeries(id: id, name: rec["name"]?.asString ?? rec["title"]?.asString ?? id)
        })
    }
}
