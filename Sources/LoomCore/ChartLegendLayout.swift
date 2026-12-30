public enum ChartLegendLayout {
    public static func titles(from series: Value) -> [String] {
        ChartData.parse(x: .null, series: series, includeValues: false).series.map(\.name)
    }
}
