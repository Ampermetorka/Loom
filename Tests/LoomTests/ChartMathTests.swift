import LoomGeometry
import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class ChartMathTests: XCTestCase {
    private final class FixedMeasurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize { CGSize(width: 40, height: 16) }
        func imageSize(_ element: Element) -> CGSize { CGSize(width: 16, height: 16) }
    }

    func testChartKeepsMisorderedSamplesAlignedAndFormatsExtremeCoordinates() {
        let data = ChartData.parse(x: [3, 1, 2], series: [["values": [30, 10, 20]]])
        XCTAssertEqual(data.x, [1, 2, 3])
        XCTAssertEqual(data.series.first?.values, [10, 20, 30])
        XCTAssertFalse(ChartMath.formatXLabel(Double.greatestFiniteMagnitude, format: .day).isEmpty)
        XCTAssertFalse(ChartMath.formatDetailDate(Double.infinity).isEmpty)
    }

    func testChartAlignsVariableLengthSeriesBeforeSummarizing() {
        let data = ChartData.parse(x: [4, 2, 2, 3], series: [
            ["id": "long", "values": [.int(40), .int(21), .int(22), .int(30), .int(999)]],
            ["title": "Short", "values": [.string("4.5"), .bool(true)]],
            .null,
            ["name": "Absent"]
        ])
        XCTAssertEqual(data.x, [2, 2, 3, 4])
        XCTAssertEqual(data.series.map(\.id), ["long", "y1", "y3"])
        XCTAssertEqual(data.series.map(\.name), ["long", "Short", "Absent"])
        XCTAssertEqual(data.series.map(\.values), [[21, 22, 30, 40], [1, 0, 0, 4.5], [0, 0, 0, 0]])
        XCTAssertFalse(data.isSyntheticX)

        let axis = Value.list((0..<300).reversed().map(Value.int))
        let values = Value.list((0..<295).map { .double(Double($0) * 2) })
        let reordered = ChartData.parse(x: axis, series: [["values": values]])
        XCTAssertEqual(Array(reordered.series[0].values.prefix(6)), [0, 0, 0, 0, 0, 588])
        XCTAssertEqual(lineRange(reordered, 0..<64), 0...588)
        XCTAssertEqual(lineRange(reordered, 25..<295), 10...548)
    }

    private func lineRange(_ data: ChartData, _ window: Range<Int>) -> ClosedRange<Double> {
        ChartMath.visibleYRange(data: data, type: .line, visible: [true], window: window, dualAxis: false).left
    }

    func testChartSynthesizesTheAxisAndKeepsMetadataOnlyMode() {
        let series: Value = [["values": [.double(.infinity), .double(.nan), .double(1e101), .int(-3)]],
                             ["color": "#ABCDEF", "values": [2]]]
        let data = ChartData.parse(x: [], series: series)
        XCTAssertEqual(data.x, [0, 1, 2, 3])
        XCTAssertEqual(data.series.map(\.values), [[0, 0, 1e100, -3], [2, 0, 0, 0]])
        XCTAssertTrue(data.isSyntheticX)
        XCTAssertFalse(ChartData.parse(x: [], series: []).isSyntheticX)

        let metadata = ChartData.parse(x: [99], series: series, includeValues: false)
        XCTAssertTrue(metadata.x.isEmpty)
        XCTAssertTrue(metadata.isSyntheticX)
        XCTAssertEqual(metadata.series.map(\.values), [[], []])
        XCTAssertEqual(metadata.series[1].color, ColorRef(string: "#ABCDEF"))
    }

    func testDateFormattingUsesGraphUICalendarAndDateStyles() {
        let timestamp = 1_704_196_800.0
        let date = Date(timeIntervalSince1970: timestamp)
        var calendar = Calendar.current
        calendar.locale = Locale(identifier: "en_US_POSIX")
        calendar.timeZone = TimeZone(secondsFromGMT: 0)!
        let formatter = DateFormatter()
        formatter.locale = SystemLocale.dates
        formatter.calendar = calendar
        formatter.timeZone = .current
        formatter.dateFormat = "HH:mm"
        XCTAssertEqual(ChartMath.formatXLabel(timestamp, format: .minutes5), formatter.string(from: date))
        XCTAssertEqual(ChartMath.formatDetailDate(timestamp, zoomed: true), formatter.string(from: date))
        formatter.setLocalizedDateFormatFromTemplate("MMMd")
        XCTAssertEqual(ChartMath.formatXLabel(timestamp, format: .day), formatter.string(from: date))
        formatter.dateStyle = .medium
        XCTAssertEqual(ChartMath.formatDetailDate(timestamp), formatter.string(from: date))
        let earlier = date.addingTimeInterval(-86_400)
        let dates = [earlier.timeIntervalSince1970, timestamp]
        let expectedRange = formatter.string(from: earlier.addingTimeInterval(3_600)) + " - " + formatter.string(from: date)
        XCTAssertEqual(ChartMath.formatRangeTitle(x: dates, range: 0...1, xFormat: .day, stepInterval: 86_400), expectedRange)
        formatter.dateStyle = .full
        XCTAssertEqual(ChartMath.formatDayTitle(timestamp), formatter.string(from: date))
    }

    func testDataCacheTracksNestedEditsAndEmptyInputs() {
        let cache = ChartDataCache()
        let x: Value = [0, 1]
        var values: [Value] = [2, 4]
        var series: [Value] = [.record(["values": .list(values), "title": "Original"])]
        let first = cache.resolve(x: x, series: .list(series))

        values[1] = 8
        series[0] = .record(["values": .list(values), "title": "Edited"])
        let edited = cache.resolve(x: x, series: .list(series))
        XCTAssertEqual(first.series[0].values, [2, 4])
        XCTAssertEqual(edited.series[0].values, [2, 8])
        XCTAssertEqual(edited.series[0].name, "Edited")

        cache.clear()
        XCTAssertEqual(cache.resolve(x: .null, series: .null), ChartData.parse(x: .null, series: .null))
    }

    func testSeriesEditsPreserveAlignmentAndExtrema() {
        let cache = ChartDataCache()
        let x: Value = .list((0..<320).reversed().map(Value.int))
        let fixed: Value = .record(["values": .list((0..<300).map(Value.int))])
        var changing: Value = .record(["values": [3, 5]])
        func check(_ axis: Value, _ items: [Value]) {
            XCTAssertEqual(cache.resolve(x: axis, series: .list(items)), ChartData.parse(x: axis, series: .list(items)))
        }
        check(x, [fixed, changing])
        changing = .record(["title": "Updated", "values": [7, 9]])
        check(x, [fixed, changing])
        check(.list((0..<320).map(Value.int)), [fixed, changing])
        check(.null, [fixed, changing])
        check(.null, [fixed, .record(["values": .list(Array(repeating: 1, count: 330))])])
        check(.null, [fixed, changing])
    }

    func testSeriesEditsDoNotReuseCompactedOrMovedRows() {
        let cache = ChartDataCache()
        let x: Value = [0, 1, 2]
        let a: Value = .record(["values": [1, 2]])
        let b: Value = .record(["values": [3, 4]])
        for items: [Value] in [[.null, a, b], [b, a], [a, b], [.null, b], [a, b], [a], [b, a]] {
            let input = Value.list(items)
            XCTAssertEqual(cache.resolve(x: x, series: input), ChartData.parse(x: x, series: input))
        }
    }

    func testSeriesCacheRespectsLimitAcrossInsertions() {
        let cache = ChartDataCache()
        let x: Value = [0, 1]
        var items: [Value] = (0..<258).map { .record(["values": .list([.int($0)])]) }
        func check() {
            let input = Value.list(items)
            XCTAssertEqual(cache.resolve(x: x, series: input), ChartData.parse(x: x, series: input))
        }
        check()
        items.insert(.null, at: 254)
        check()
        items.removeFirst()
        check()
        items.swapAt(255, 256)
        check()
    }

    func testDataCacheHitsOnSameStorageAndInvalidatesOnChange() {
        let cache = ChartDataCache()
        let xVal: Value = .list((0..<100).map { .double(Double($0)) })
        let sVal: Value = .list([
            .record(["id": "y0", "name": "Joined", "color": "#34C759", "values": .list((0..<100).map { .double(Double($0 * 2)) })])
        ])
        let first = cache.resolve(x: xVal, series: sVal)
        let second = cache.resolve(x: xVal, series: sVal)
        XCTAssertEqual(first, second)
        XCTAssertEqual(first.count, 100)
        XCTAssertEqual(first.series[0].values[50], 100)

        let sVal2: Value = .list([
            .record(["id": "y0", "name": "Joined", "color": "#34C759", "values": .list((0..<100).map { .double(Double($0 * 3)) })])
        ])
        let third = cache.resolve(x: xVal, series: sVal2)
        XCTAssertEqual(third.series[0].values[50], 150)
    }

    func testCompilerRoundTripZeroLayoutBindingsAndZoomActions() throws {
        let source = """
        state range = [0.2, 0.8]
        state visible = ["y0", "y1"]
        state zoomedX = 0.0
        state zoomedIdx = -1
        state zoomOutCount = 0
        state x = [1704067200, 1704153600, 1704240000]
        state series = [
            ["id": "y0", "name": "Joined", "color": "#34C759", "values": [10, 20, 30]],
            ["id": "y1", "name": "Left", "color": "#FF3B30", "values": [2, 5, 1]]
        ]

        VStack(spacing: 0) {
            Chart(type: .line, series: series, x: x, range: $range, visible: $visible, zoomable: true, style: .glass)
                .onZoom { zoomedX = x; zoomedIdx = index }
                .onZoomOut { zoomOutCount += 1 }
            ChartPreview(type: .line, series: series, x: x, range: $range, visible: $visible)
            ChartLegend(series: series, visible: $visible)
        }
        """
        let doc = try LoomCompiler.compile(source)
        let data = doc.encoded()
        let decoded = try Document(data: data)
        XCTAssertEqual(doc, decoded)

        let runtime = try XCTUnwrap(LoomHeadlessPage.open(document: decoded, trust: .untrusted))
        let layout = LoomHostLayout(measurer: FixedMeasurer())
        layout.placePage(runtime, in: CGSize(width: 360, height: 600))
        _ = runtime.flush()

        let stack = runtime.root!
        XCTAssertEqual(stack.children.count, 3)
        let chart = stack.children[0]
        let preview = stack.children[1]
        let legend = stack.children[2]
        XCTAssertEqual(chart.kind, NodeKind.chart)
        XCTAssertEqual(preview.kind, NodeKind.chartPreview)
        XCTAssertEqual(legend.kind, NodeKind.chartLegend)
        XCTAssertEqual(chart.frame.height, 250)
        XCTAssertEqual(preview.frame.height, 48)
        XCTAssertEqual(legend.frame.height, 30)

        runtime.writeChartRange(preview, 0.3...0.9)
        let rangeUpdate = runtime.flush()
        XCTAssertFalse(rangeUpdate.needsLayout)
        XCTAssertEqual(ChartRange.parse(chart.style.chartRange), 0.3...0.9)

        runtime.writeChartVisible(legend, ["y0"])
        let visUpdate = runtime.flush()
        XCTAssertFalse(visUpdate.needsLayout)
        XCTAssertEqual(chart.style.chartVisible.asList?.compactMap { $0.asString }, ["y0"])

        runtime.performChartZoom(chart, x: 1_704_153_600, index: 1)
        _ = runtime.flush()
        XCTAssertEqual(runtime.value(of: "zoomedX")?.asDouble ?? 0, 1_704_153_600, accuracy: 1e-6)
        XCTAssertEqual(runtime.value(of: "zoomedIdx")?.asInt, 1)

        runtime.performChartZoomOut(chart)
        _ = runtime.flush()
        XCTAssertEqual(runtime.value(of: "zoomOutCount")?.asInt, 1)
    }

    func testShortChartRangesKeepTheirVisibleDatesAtMidnight() {
        let midnight = Calendar.current.startOfDay(for: Date(timeIntervalSince1970: 1_704_196_800)).timeIntervalSince1970
        let first = midnight - 1_800
        let last = midnight - 300
        let title = ChartMath.formatRangeTitle(x: [first, last], range: 0...1, xFormat: .minutes5, stepInterval: 300)
        XCTAssertEqual(title, ChartMath.formatDayTitle(first))
        let end = midnight + 300
        let crossing = ChartMath.formatRangeTitle(x: [first, end], range: 0...1, xFormat: .minutes5, stepInterval: 300)
        XCTAssertEqual(crossing, ChartMath.formatDetailDate(first) + " - " + ChartMath.formatDetailDate(end))
        let single = ChartMath.formatRangeTitle(x: [last], range: 0...1, xFormat: .hour, stepInterval: 3_600)
        XCTAssertEqual(single, ChartMath.formatDayTitle(last))
    }

    func testChartDataStepIntervalFallbackAndDateRangeTitles() {
        let s = ChartSeries(id: "y0", name: "A", color: nil, darkColor: nil, values: [1, 2, 3])
        XCTAssertEqual(ChartData(x: [10, 10, 20], series: [s]).stepInterval, 5)
        XCTAssertEqual(ChartData(x: [10, 10, 10], series: [s]).stepInterval, 1)
        XCTAssertEqual(ChartData(x: [5], series: [ChartSeries(id: "y0", name: "A", color: nil, darkColor: nil, values: [1])]).stepInterval, 1)
        XCTAssertEqual(ChartData(x: [], series: []).stepInterval, 1)

        XCTAssertEqual(ChartMath.formatRangeTitle(x: [], range: 0...1, xFormat: .day, stepInterval: 86_400), "")
        XCTAssertEqual(ChartMath.formatRangeTitle(x: [.nan, 1_704_067_200], range: 0...1, xFormat: .day, stepInterval: 86_400), "")

        let day = 1_704_196_800.0
        let sameDay = ChartMath.formatRangeTitle(x: [day, day + 3_600], range: 0...1, xFormat: .day, stepInterval: 3_600)
        XCTAssertEqual(sameDay, ChartMath.formatDayTitle(day + 3_600))
        XCTAssertEqual(ChartMath.formatRangeTitle(x: [day, day + 86_400], range: 0...1, xFormat: .day, stepInterval: 86_400, type: .step, dualAxis: false), "")
        XCTAssertFalse(ChartMath.formatRangeTitle(x: [day, day + 86_400], range: 0...1, xFormat: .day, stepInterval: 86_400, type: .step, dualAxis: true).isEmpty)
        XCTAssertFalse(ChartMath.formatRangeTitle(x: [day, day + 86_400 * 3], range: 0...1, xFormat: .day, stepInterval: 86_400, type: .bars).isEmpty)
    }

    func testConcurrentTickAndDateFormattingMatchesSequentialResults() {
        let scale = ChartMath.verticalScale(range: 0...45_000, plotHeight: 350)
        let tonScale = ChartMath.verticalScale(range: 0...5_000_000_000, plotHeight: 350)
        let timestamp = 1_704_196_800.0
        let dates = [timestamp - 86_400 * 3, timestamp]
        let expectedTicks = ChartMath.verticalTicks(scale: scale, displayedRange: scale.range).map(\.label)
        let expectedTon = ChartMath.verticalTicks(scale: tonScale, displayedRange: tonScale.range, currency: "TON", rate: 5.2).map(\.label)
        let expectedXDay = ChartMath.formatXLabel(timestamp, format: .day)
        let expectedXHour = ChartMath.formatXLabel(timestamp, format: .hour)
        let expectedDetail = ChartMath.formatDetailDate(timestamp)
        let expectedRange = ChartMath.formatRangeTitle(x: dates, range: 0...1, xFormat: .day, stepInterval: 86_400)

        let lock = NSLock()
        var failures: [String] = []
        DispatchQueue.concurrentPerform(iterations: 6) { worker in
            for i in 0..<25 {
                let ticks = ChartMath.verticalTicks(scale: scale, displayedRange: scale.range).map(\.label)
                let ton = ChartMath.verticalTicks(scale: tonScale, displayedRange: tonScale.range, currency: "TON", rate: 5.2).map(\.label)
                let xDay = ChartMath.formatXLabel(timestamp, format: .day)
                let xHour = ChartMath.formatXLabel(timestamp, format: .hour)
                let detail = ChartMath.formatDetailDate(timestamp)
                let range = ChartMath.formatRangeTitle(x: dates, range: 0...1, xFormat: .day, stepInterval: 86_400)
                if ticks != expectedTicks || ton != expectedTon || xDay != expectedXDay || xHour != expectedXHour || detail != expectedDetail || range != expectedRange {
                    lock.lock()
                    failures.append("worker \(worker) iter \(i)")
                    lock.unlock()
                }
            }
        }
        XCTAssertTrue(failures.isEmpty, "Mismatches: \(failures.prefix(5))")
    }
}
