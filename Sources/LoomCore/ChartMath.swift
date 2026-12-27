import CLoomBridge
import LoomGeometry
import Foundation

public enum ChartMath {
    public static func visibleIndexWindow(x: [Double], range: ClosedRange<Double>, bleed: Int = 1, leadingInterval: Double = 0) -> Range<Int> {
        let n = x.count
        guard n > 0 else { return 0..<0 }
        if n == 1 { return 0..<1 }
        let xMin = x[0] - leadingInterval
        let xMax = x[n - 1]
        let span = xMax - xMin
        if span <= 0 || !span.isFinite { return 0..<n }
        let loX = xMin + range.lowerBound * span
        let hiX = xMin + range.upperBound * span
        let start = lowerBound(x, target: loX)
        let end = upperBound(x, target: hiX)
        let clampedLo = Swift.max(0, Swift.min(n - 1, start - bleed))
        let clampedHi = Swift.max(clampedLo + 1, Swift.min(n, end + bleed))
        return clampedLo..<clampedHi
    }

    public static func verticalScaleWindow(
        x: [Double], range: ClosedRange<Double>, leadingInterval: Double = 0
    ) -> Range<Int> {
        guard let first = x.first, let last = x.last else { return 0..<0 }
        let start = first - leadingInterval
        let span = last - start
        let lower = start + range.lowerBound * span
        let upper = start + range.upperBound * span
        let lowerIndex: Int
        let upperIndex: Int
        if leadingInterval > 0 {
            lowerIndex = lowerBound(x, target: lower)
            upperIndex = upperBound(x, target: upper)
        } else {
            let firstAtOrAfter = lowerBound(x, target: lower)
            let firstAfter = upperBound(x, target: upper)
            lowerIndex = firstAtOrAfter < x.count && x[firstAtOrAfter] == lower ? firstAtOrAfter : max(0, firstAtOrAfter - 1)
            upperIndex = firstAfter > 0 && x[firstAfter - 1] == upper ? firstAfter - 1 : firstAfter
        }
        let firstIndex = min(x.count - 1, lowerIndex)
        let lastIndex = max(firstIndex, min(x.count - 1, upperIndex))
        return firstIndex..<(lastIndex + 1)
    }

    public static func lowerBound(_ sorted: [Double], target: Double) -> Int {
        sorted.prefixEnd { $0 < target }
    }

    public static func upperBound(_ sorted: [Double], target: Double) -> Int {
        sorted.prefixEnd { $0 <= target }
    }

    public static func visibleYRange(
        data: ChartData,
        type: ChartType,
        visible: [Bool],
        weights: [Double]? = nil,
        window: Range<Int>,
        dualAxis: Bool
    ) -> (left: ClosedRange<Double>, right: ClosedRange<Double>?) {
        let weights = weights ?? Self.weights(visible, count: data.series.count)
        var limits = [0.0, 0, 0, 0]
        let isKnown = data.kept.fill(&limits) {
            loom_charts_limits($0, type.number, max(0, window.lowerBound), max(0, window.upperBound), dualAxis, weights, weights.count, &$1, $1.count)
        }
        guard isKnown else { return (0...1, dualAxis ? (0...1) : nil) }
        return (limits[0]...limits[1], limits[2] < limits[3] ? limits[2]...limits[3] : nil)
    }

    private static func weights(_ visible: [Bool], count: Int) -> [Double] {
        (0..<count).map { $0 >= visible.count || visible[$0] ? 1 : 0 }
    }

    public static func pixelColumnSamples(
        x: [Double], y: [Double], window: Range<Int>, lowerX: Double, upperX: Double, columns: Int, into indices: inout [Int]
    ) {
        pixelColumnSamples(x: x, y: y, window: window, lowerX: lowerX, upperX: upperX, columns: columns,
                           preserveColumnEndpoints: false, into: &indices)
    }

    static func pixelColumnSamples(
        x: [Double], y: [Double], window: Range<Int>, lowerX: Double, upperX: Double, columns: Int,
        preserveColumnEndpoints: Bool, into indices: inout [Int]
    ) {
        indices.removeAll(keepingCapacity: true)
        let lo = max(0, window.lowerBound)
        let hi = min(x.count, y.count, window.upperBound)
        guard lo < hi else { return }
        let span = upperX - lowerX
        guard columns > 0, span > 0, span.isFinite, hi - lo > columns else {
            indices.append(contentsOf: lo..<hi)
            return
        }

        let runs = columnRuns(x: x, window: lo..<hi, lower: lowerX, upper: upperX, columns: columns)
        indices = columnSamples(y: y, runs: runs, endpoints: preserveColumnEndpoints)
    }

    package static func pixelColumnRuns(
        x: [Double], window: Range<Int>, lowerX: Double, upperX: Double, columns: Int, into runs: inout [Range<Int>]
    ) {
        runs = columnRuns(x: x, window: window.clamped(to: x.indices), lower: lowerX, upper: upperX, columns: columns).map { $0.first..<$0.end }
    }

    private static func columnRuns(x: [Double], window: Range<Int>, lower: Double, upper: Double, columns: Int) -> [LoomChartRun] {
        guard columns > 0, window.count > columns else { return [] }
        var runs = [LoomChartRun](repeating: LoomChartRun(), count: window.count)
        let count = loom_charts_runs(x, x.count, window.lowerBound, window.upperBound, lower, upper, columns, &runs, runs.count)
        return Array(runs.prefix(count))
    }

    package static func pixelColumnSamples(
        y: [Double], runs: [Range<Int>], preserveColumnEndpoints: Bool = false, into indices: inout [Int]
    ) {
        indices = columnSamples(y: y, runs: runs.map { LoomChartRun(first: $0.lowerBound, end: $0.upperBound) }, endpoints: preserveColumnEndpoints)
    }

    private static func columnSamples(y: [Double], runs: [LoomChartRun], endpoints: Bool) -> [Int] {
        var samples = [Int](repeating: 0, count: runs.count * (endpoints ? 4 : 2) + 2)
        let count = loom_charts_samples(y, y.count, runs, runs.count, endpoints, &samples, samples.count)
        return Array(samples.prefix(count))
    }

    public static func decimateBars(
        x: [Double],
        series: [ChartSeries],
        weights: [Double],
        window: Range<Int>,
        maxBuckets: Int,
        stepInterval: Double
    ) -> [ChartBarBucket] {
        let first = max(0, window.lowerBound), end = max(first, min(x.count, window.upperBound))
        let buckets = max(8, maxBuckets), width = 3 + series.count
        var numbers = [Double](repeating: 0, count: min(end - first, buckets) * width)
        let isKnown = ChartData(x: x, series: series).kept.fill(&numbers) {
            loom_charts_buckets($0, first, end, buckets, stepInterval, weights, weights.count, &$1, $1.count)
        }
        guard isKnown else { return [] }
        return stride(from: 0, to: numbers.count, by: width).map {
            ChartBarBucket(x: numbers[$0], width: numbers[$0 + 1], index: Int(numbers[$0 + 2]), values: Array(numbers[($0 + 3)..<($0 + width)]))
        }
    }

    public static func decimateStacked(
        x: [Double],
        series: [ChartSeries],
        weights: [Double],
        window: Range<Int>,
        maxBuckets: Int,
        normalized: Bool
    ) -> (xs: [Double], bands: [[Double]]) {
        let first = max(0, window.lowerBound), end = max(first, min(x.count, window.upperBound))
        let buckets = max(16, maxBuckets), width = min(end - first, buckets)
        var numbers = [Double](repeating: 0, count: 1 + (series.count + 1) * width)
        let isKnown = ChartData(x: x, series: series).kept.fill(&numbers) {
            loom_charts_bands($0, first, end, buckets, normalized, weights, weights.count, &$1, $1.count)
        }
        guard isKnown, numbers[0] > 0 else { return ([], []) }
        let rows = (0...series.count).map { Array(numbers[(1 + $0 * width)...].prefix(Int(numbers[0]))) }
        return (rows[0], Array(rows.dropFirst()))
    }

    public static func verticalScale(
        range: ClosedRange<Double>,
        plotHeight: CGFloat,
        percent: Bool = false
    ) -> ChartVerticalScale {
        if percent {
            return ChartVerticalScale(start: 0, step: 25, count: 5, intervals: 4, fractionDigits: 0)
        }

        let spacing = (range.upperBound - range.lowerBound) / (Double(plotHeight) / 85)
        guard spacing.isFinite, spacing > 0 else { return ChartVerticalScale() }

        var offset = spacing
        var multiplier = 1.0
        var divisor = 1.0
        var fractionDigits = 2
        while offset > 10 {
            offset /= 10
            multiplier *= 10
        }
        while offset < 1 {
            offset *= 10
            divisor *= 10
            fractionDigits += 1
        }

        let anchor = [8.0, 5.0, 2.5, 2.0, 1.0].first { offset > $0 } ?? 1
        let step = anchor * multiplier / divisor
        let start = floor(range.lowerBound / step) * step
        let intervals = ceil((range.upperBound - start) / step)
        guard start.isFinite, step.isFinite, step > 0, intervals > 0, intervals <= 512 else {
            return ChartVerticalScale()
        }
        let count = Int(intervals)
        return ChartVerticalScale(start: start, step: step, count: count, intervals: count, fractionDigits: fractionDigits)
    }

    public static func alignedVerticalScales(
        left: ChartVerticalScale,
        right: ChartVerticalScale,
        leftVisible: Bool,
        rightVisible: Bool
    ) -> (left: ChartVerticalScale, right: ChartVerticalScale) {
        let count = max(leftVisible ? left.count : 0, rightVisible ? right.count : 0)
        guard count > 0 else { return (left, right) }
        var left = left
        var right = right
        left.count = leftVisible ? count : 0
        right.count = rightVisible ? count : 0
        left.intervals = count
        right.intervals = count
        return (left, right)
    }

    private static func verticalTickComponents(_ value: Double, currency: String) -> (scaled: Double, suffix: String, decimalShift: Int) {
        if currency == "TON" {
            return (value / 1_000_000_000, "", 9)
        }
        if currency.isEmpty {
            if abs(value) >= 1_000_000 { return (value / 1_000_000, "M", 6) }
            if abs(value) >= 10_000 { return (value / 1_000, "K", 3) }
        }
        return (value, "", 0)
    }

    private static func formatUsdAmount(_ converted: Double) -> String {
        "~$" + FixedText.string(converted, digits: abs(converted) > 1 ? 1 : 3)
    }

    public static func verticalTicks(
        scale: ChartVerticalScale,
        displayedRange: ClosedRange<Double>,
        currency: String = "",
        rate: Double? = nil
    ) -> [ChartYTick] {
        let visibleSpan = displayedRange.upperBound - displayedRange.lowerBound
        guard visibleSpan > 0, scale.count > 0 else { return [] }
        let isTON = currency == "TON"
        let lastTick = scale.start + Double(scale.count - 1) * scale.step
        let largest = max(abs(scale.start), abs(lastTick))
        let shift = verticalTickComponents(largest, currency: currency).decimalShift
        var fractionDigits = isTON ? 9 : scale.fractionDigits
        if !isTON, shift > 0, scale.step > 0 {
            let digitsForStep = Double(shift) - log10(scale.step)
            if digitsForStep > Double(fractionDigits) {
                fractionDigits = Int(ceil(digitsForStep)) + 1
            }
        }
        return ChartFormatters.withTickFormatter(isTON: isTON, fractionDigits: fractionDigits) { formatter in
            var ticks: [ChartYTick] = []
            ticks.reserveCapacity(scale.count)
            for index in 0..<scale.count {
                let value = scale.start + Double(index) * scale.step
                let isWholeNanoton = value == value.rounded()
                if isTON, !isWholeNanoton { continue }
                let label: String
                if let rate {
                    label = formatUsdAmount((isTON ? value / 1_000_000_000 : value) * rate)
                } else {
                    let (scaledValue, suffix, _) = verticalTickComponents(value, currency: currency)
                    label = (formatter.string(from: NSNumber(value: scaledValue)) ?? "") + suffix
                }
                ticks.append(ChartYTick(value: value, normalizedY: (value - displayedRange.lowerBound) / visibleSpan, label: label))
            }
            return ticks
        }
    }

    public static func formatScaleNumber(_ value: Double) -> String {
        if !value.isFinite { return "0" }
        let sign = value < 0 ? "-" : ""
        let absVal = abs(value)
        if absVal < 1e-6 { return "0" }
        if absVal >= 999_950_000 {
            return sign + trimFraction(absVal / 1_000_000_000, digits: 1) + "B"
        }
        if absVal >= 999_950 {
            return sign + trimFraction(absVal / 1_000_000, digits: 1) + "M"
        }
        if absVal >= 999.95 {
            return sign + trimFraction(absVal / 1_000, digits: 1) + "K"
        }
        if abs(absVal - absVal.rounded()) < 1e-6 {
            return sign + String(Int64(absVal.rounded()))
        }
        if absVal < 1 {
            let magnitude = trimFraction(absVal, digits: 2)
            return magnitude == "0" ? magnitude : sign + magnitude
        }
        return sign + trimFraction(absVal, digits: 1)
    }

    private static func formatGroupedInteger(_ value: Int64) -> String {
        let negative = value < 0
        var magnitude = value.magnitude
        if magnitude < 1_000 {
            return String(value)
        }
        var reversed: [UInt8] = []
        reversed.reserveCapacity(26)
        var group = 0
        while magnitude > 0 {
            if group == 3 {
                reversed.append(32)
                group = 0
            }
            reversed.append(48 &+ UInt8(magnitude % 10))
            magnitude /= 10
            group += 1
        }
        if negative { reversed.append(45) }
        reversed.reverse()
        return String(decoding: reversed, as: UTF8.self)
    }

    public static func formatDetailNumber(_ value: Double) -> String {
        if !value.isFinite { return "0" }
        if abs(value - value.rounded()) < 1e-6 && abs(value) < 9e15 {
            return formatGroupedInteger(Int64(value.rounded()))
        }
        let text = trimFraction(value, digits: 2)
        let whole = text.prefix { $0 != "." }
        guard abs(value) >= 999, abs(value) < 9e15, let integer = Int64(whole) else { return text }
        return formatGroupedInteger(integer) + text[whole.endIndex...]
    }

    public static func formatCurrencyDetail(_ value: Double, currency: String) -> String {
        if currency == "TON" {
            return trimFraction(value / 1_000_000_000, digits: 9)
        }
        return formatDetailNumber(value)
    }

    public static func formatUsd(_ value: Double, currency: String, rate: Double) -> String {
        guard rate > 0 && rate.isFinite else { return "" }
        let units = currency == "TON" ? value / 1_000_000_000 : value
        return formatUsdAmount(units * rate)
    }

    private static func trimFraction(_ value: Double, digits: Int) -> String {
        let formatted = digits == 9 ? String(format: "%.9f", value) : FixedText.string(value, digits: digits)
        let utf8 = formatted.utf8
        guard utf8.contains(46) else { return formatted }
        var end = utf8.endIndex
        while end > utf8.startIndex {
            let prev = utf8.index(before: end)
            let byte = utf8[prev]
            if byte == 48 {
                end = prev
            } else {
                if byte == 46 { end = prev }
                break
            }
        }
        return end == utf8.endIndex ? formatted : String(decoding: utf8[..<end], as: UTF8.self)
    }

    public static func resolvedXFormat(_ xFormat: ChartXFormat, x: [Double], stepInterval: Double) -> ChartXFormat {
        if xFormat != .auto { return xFormat }
        guard let first = x.first, let last = x.last else { return .day }
        if first >= 0 && last <= 24 && stepInterval <= 2 { return .timeOfDay }
        if stepInterval > 0 && stepInterval <= 600 { return .minutes5 }
        if stepInterval > 0 && stepInterval < 43_200 { return .hour }
        return .day
    }

    public static func horizontalTicks(
        x: [Double],
        plotWidth: CGFloat,
        sideInset: CGFloat = 0,
        xFormat: ChartXFormat,
        stepInterval: Double,
        range: ClosedRange<Double>,
        type: ChartType = .line
    ) -> [ChartXTick] {
        var labels = ChartXLabels()
        return labels.ticks(x: x, plotWidth: plotWidth, sideInset: sideInset, xFormat: xFormat, stepInterval: stepInterval, range: range, type: type)
    }

    public static func horizontalTickIndices(
        x: [Double], plotWidth: CGFloat, sideInset: CGFloat, format: ChartXFormat, stepInterval: Double,
        range: ClosedRange<Double>, type: ChartType, into indices: inout [Int]
    ) {
        indices.removeAll(keepingCapacity: true)
        guard let first = x.first, let last = x.last, plotWidth > 0, stepInterval > 0 else { return }
        let daily = format == .day || format == .timeOfDay

        let start = first - type.leadingInterval(step: stepInterval)
        let span = last - start
        let lower = start + range.lowerBound * span
        let upper = start + range.upperBound * span
        let visibleSpan = upper - lower
        let maxLabels = Double(plotWidth) / (daily ? 50 : 40)
        let visibleSamples = samplePosition(of: upper, in: x, stepInterval: stepInterval)
            - samplePosition(of: lower, in: x, stepInterval: stepInterval)
        let targetStride = visibleSamples / maxLabels
        var stride = 1
        while Double(stride) < targetStride && stride < x.count {
            stride *= 2
        }

        let bleed = Double(sideInset / plotWidth) * visibleSpan
        let firstVisibleIndex = upperBound(x, target: lower - bleed)
        let anchor = x.count - 1
        guard firstVisibleIndex <= anchor else { return }
        var index = anchor - (anchor - firstVisibleIndex) / stride * stride
        let minimumDistance = visibleSpan / maxLabels
        let rightEdge = upper + bleed
        while index <= anchor {
            let value = x[index]
            let next = index + stride
            if let previous = indices.last, value - x[previous] < minimumDistance {
                if value <= rightEdge, next > anchor || x[next] > rightEdge {
                    indices[indices.count - 1] = index
                }
            } else {
                indices.append(index)
            }
            if value > rightEdge { break }
            index = next
        }
    }

    private static func samplePosition(of value: Double, in x: [Double], stepInterval: Double) -> Double {
        let next = lowerBound(x, target: value)
        guard next > 0 else { return (value - x[0]) / stepInterval }
        guard next < x.count else { return Double(x.count - 1) }
        return Double(next) - (x[next] - value) / (x[next] - x[next - 1])
    }

    public static func formatXLabel(_ xValue: Double, format: ChartXFormat) -> String {
        if format == .timeOfDay || (format == .auto && (0...24).contains(xValue)) {
            guard let hour = Int(exactly: xValue.rounded(.towardZero)), (0...24).contains(hour) else {
                return formatScaleNumber(xValue)
            }
            return "\(hour):00"
        }
        guard xValue.isFinite else { return formatScaleNumber(xValue) }
        let text = ChartFormatters.formatDate(Date(timeIntervalSince1970: xValue), kind: format == .hour || format == .minutes5 ? .time : .monthDay)
        return text.isEmpty ? formatScaleNumber(xValue) : text
    }

    public static func formatDetailDate(_ xValue: Double, zoomed: Bool = false) -> String {
        guard xValue.isFinite else { return formatScaleNumber(xValue) }
        let text = ChartFormatters.formatDate(Date(timeIntervalSince1970: xValue), kind: zoomed ? .time : .mediumDate)
        return text.isEmpty ? formatScaleNumber(xValue) : text
    }

    public static func formatDayTitle(_ xValue: Double) -> String {
        ChartFormatters.formatDate(Date(timeIntervalSince1970: xValue), kind: .fullDate)
    }

    public static func formatRangeTitle(
        x: [Double],
        range: ClosedRange<Double>,
        xFormat: ChartXFormat,
        stepInterval: Double,
        type: ChartType = .line,
        dualAxis: Bool = false
    ) -> String {
        guard let first = x.first, let last = x.last, first.isFinite, last.isFinite else { return "" }
        let effective = resolvedXFormat(xFormat, x: x, stepInterval: stepInterval)
        if effective == .timeOfDay || (type == .step && !dualAxis) { return "" }

        let leadingInterval = type.leadingInterval(step: stepInterval)
        let start = first - leadingInterval
        let span = last - start
        let offset: Double
        switch type {
        case .line, .area: offset = 3600
        case .bars, .stackedBars: offset = leadingInterval
        case .pie: offset = 86_401
        case .step: offset = 3600
        default: offset = 1
        }
        let lower = start + range.lowerBound * span
        let upper = start + range.upperBound * span
        let from = lower + offset <= upper ? lower + offset : lower
        return ChartFormatters.formatRange(from: Date(timeIntervalSince1970: from), to: Date(timeIntervalSince1970: upper))
    }

    public static func hitTestCartesian(
        x: [Double],
        range: ClosedRange<Double>,
        normalizedX: Double,
        stepInterval: Double,
        stepMidpointOffset: Bool,
        leadingInterval: Double = 0
    ) -> ChartHitResult? {
        let n = x.count
        guard n > 0 else { return nil }
        if n == 1 { return ChartHitResult(index: 0, x: x[0], normalizedX: 0.5) }
        let clamped = Swift.max(0, Swift.min(1, normalizedX))
        let xMin = x[0] - leadingInterval
        let xMax = x[n - 1]
        let span = xMax - xMin
        guard span > 0 else { return ChartHitResult(index: 0, x: x[0], normalizedX: 0) }
        let visLo = xMin + range.lowerBound * span
        let visHi = xMin + range.upperBound * span
        let visSpan = Swift.max(1e-9, visHi - visLo)
        var targetX = visLo + clamped * visSpan
        if stepMidpointOffset && leadingInterval > 0 {
            let index = min(n - 1, lowerBound(x, target: targetX))
            let left = index == 0 ? xMin : x[index - 1]
            let midpoint = left + (x[index] - left) * 0.5
            let normalized = max(0, min(1, (midpoint - visLo) / visSpan))
            return ChartHitResult(index: index, x: x[index], normalizedX: normalized)
        }
        if stepMidpointOffset { targetX += stepInterval * 0.5 }
        let pos = lowerBound(x, target: targetX)
        let idx: Int
        if pos <= 0 {
            idx = 0
        } else if pos >= n {
            idx = n - 1
        } else {
            idx = abs(x[pos] - targetX) < abs(x[pos - 1] - targetX) ? pos : pos - 1
        }
        let anchorX = stepMidpointOffset ? (x[idx] - stepInterval * 0.5) : x[idx]
        let norm = Swift.max(0, Swift.min(1, (anchorX - visLo) / visSpan))
        return ChartHitResult(index: idx, x: x[idx], normalizedX: norm)
    }

    public static func pieZoomWindow(around index: Int, count: Int) -> Range<Int> {
        let width = min(7, max(0, count))
        let start = max(0, min(count - width, index - width / 2))
        return start..<(start + width)
    }

    public static func pagedRange(index: Int, count: Int) -> ClosedRange<Double> {
        ChartPreviewInteraction.pagedRange(index: index, count: count)
    }

    public static func pagedIndex(center: Double, count: Int) -> Int {
        ChartPreviewInteraction.pagedIndex(center: center, count: count)
    }

    public static func pieSlices(
        data: ChartData,
        visible: [Bool],
        weights: [Double]? = nil,
        range: ClosedRange<Double>,
        selectedIndex: Int? = nil
    ) -> [ChartPieSlice] {
        guard !data.isEmpty else { return [] }
        let window: Range<Int>
        if let selectedIndex, data.x.indices.contains(selectedIndex) {
            window = selectedIndex..<(selectedIndex + 1)
        } else {
            window = visibleIndexWindow(x: data.x, range: range, bleed: 0)
        }
        guard window.lowerBound < window.upperBound else { return [] }
        let w = weights ?? Self.weights(visible, count: data.series.count)
        var peakValue = 0.0
        var peakWeight = 0.0
        func accumulate(valueDivisor: Double, weightDivisor: Double) -> (sums: [Double], total: Double) {
            var sums = [Double](repeating: 0, count: data.series.count)
            var grandTotal = 0.0
            for si in data.series.indices {
                let weight = si < w.count ? w[si] : 1
                guard weight.isFinite, weight > 0.001 else { continue }
                let series = data.series[si]
                let upper = Swift.min(window.upperBound, series.values.count)
                var total = 0.0
                var factor = weight / weightDivisor
                var multiplier = 1.0
                for v in series.values[min(window.lowerBound, upper)..<upper] {
                    guard v.isFinite, v > 0 else { continue }
                    peakValue = Swift.max(peakValue, v)
                    let term = v / valueDivisor
                    let next = total + term * multiplier
                    if !next.isFinite && factor < 1 {
                        multiplier = factor
                        factor = 1
                        total = total * multiplier + term * multiplier
                    } else {
                        total = next
                    }
                }
                if total > 0 { peakWeight = Swift.max(peakWeight, weight) }
                sums[si] = total * factor
                grandTotal += sums[si]
            }
            return (sums, grandTotal)
        }
        let raw = accumulate(valueDivisor: 1, weightDivisor: 1)
        let sums = raw.sums
        let (shareSums, grandTotal) = raw.total.isFinite ? raw : accumulate(valueDivisor: peakValue, weightDivisor: peakWeight)
        guard grandTotal > 0 else { return [] }
        var slices: [ChartPieSlice] = []
        slices.reserveCapacity(data.series.count)
        var angle = Double.pi / 3
        for si in data.series.indices where shareSums[si] > 0 {
            let frac = shareSums[si] / grandTotal
            let sweep = frac * Double.pi * 2.0
            let pct = Int((frac * 100.0).rounded())
            slices.append(ChartPieSlice(
                seriesIndex: si,
                sum: sums[si],
                fraction: frac,
                startAngle: angle,
                endAngle: angle + sweep,
                percentText: "\(pct)%"
            ))
            angle += sweep
        }
        return slices
    }

    public static func hitTestPie(point: CGPoint, center: CGPoint, radius: CGFloat, slices: [ChartPieSlice]) -> Int? {
        let dx = Double(point.x - center.x)
        let dy = Double(point.y - center.y)
        let dist = hypot(dx, dy)
        guard dist <= Double(radius), let firstSlice = slices.first else { return nil }
        var angle = atan2(dy, dx)
        if angle < firstSlice.startAngle { angle += Double.pi * 2.0 }
        for (idx, s) in slices.enumerated() {
            if angle >= s.startAngle && angle <= s.endAngle {
                return idx
            }
        }
        return nil
    }
}

enum ChartFormatters {
    enum DateKind {
        case monthDay
        case time
        case mediumDate
        case fullDate
    }

    private struct TickKey: Hashable {
        let localeIdentifier: String
        let isTON: Bool
        let fractionDigits: Int
    }

    private static let limit = 64
    private static let lock = NSLock()
    private static var tickCache: [TickKey: NumberFormatter] = [:]

    private static func dateCalendar(in zone: TimeZone) -> Calendar {
        var calendar = LoomLocaleFormatters.calendar(in: zone)
        calendar.locale = Locale(identifier: "en_US_POSIX")
        return calendar
    }

    static func makeDateFormatter(format: String = "", template: String? = nil, style: DateFormatter.Style? = nil, locale: Locale = SystemLocale.dates) -> DateFormatter {
        let zone = LoomLocaleFormatters.formatterZone(.current, at: Date())
        let formatter = DateFormatter()
        formatter.locale = locale
        formatter.calendar = dateCalendar(in: zone)
        formatter.dateFormat = template.map { LoomLocaleFormatters.templatePattern($0, locale: locale) } ?? format
        formatter.timeZone = zone
        if let style { formatter.dateStyle = style }
        return formatter
    }

    private static let monthDayFormatter = makeDateFormatter(template: "MMMd")
    private static let timeFormatter = makeDateFormatter(format: "HH:mm")
    private static let mediumDateFormatter = makeDateFormatter(style: .medium)
    private static let fullDateFormatter = makeDateFormatter(style: .full)

    static func withTickFormatter<T>(isTON: Bool, fractionDigits: Int, locale: Locale = SystemLocale.numbers, _ body: (NumberFormatter) -> T) -> T {
        let key = TickKey(localeIdentifier: locale.identifier, isTON: isTON, fractionDigits: fractionDigits)
        lock.lock()
        defer { lock.unlock() }
        let formatter: NumberFormatter
        if let cached = tickCache[key] {
            formatter = cached
        } else {
            if tickCache.count >= limit { tickCache.removeAll(keepingCapacity: true) }
            let created = NumberFormatter()
            created.locale = locale
            created.numberStyle = .decimal
            created.usesGroupingSeparator = !isTON
            created.groupingSeparator = " "
            created.maximumFractionDigits = fractionDigits
            tickCache[key] = created
            formatter = created
        }
        return body(formatter)
    }

    private static func text(_ formatter: DateFormatter, _ date: Date) -> String {
        let zone = LoomLocaleFormatters.formatterZone(.current, at: date)
        if formatter.timeZone != zone {
            formatter.calendar = dateCalendar(in: zone)
            formatter.timeZone = zone
        }
        return formatter.string(from: date)
    }

    static func formatDate(_ date: Date, kind: DateKind) -> String {
        lock.lock()
        defer { lock.unlock() }
        switch kind {
        case .monthDay: return text(monthDayFormatter, date)
        case .time: return text(timeFormatter, date)
        case .mediumDate: return text(mediumDateFormatter, date)
        case .fullDate: return text(fullDateFormatter, date)
        }
    }

    static func formatRange(from: Date, to: Date) -> String {
        lock.lock()
        defer { lock.unlock() }
        if dateCalendar(in: .current).isDate(from, inSameDayAs: to) {
            return text(fullDateFormatter, from)
        }
        return text(mediumDateFormatter, from) + " - " + text(mediumDateFormatter, to)
    }
}
