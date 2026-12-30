public enum LoomRevealSteps {
    public static func counts(from first: Double?, to last: Double?, total: Int) -> [Int] {
        func clamped(_ value: Double?) -> Int { Int(max(0, min(Double(total), (value ?? 0).rounded()))) }
        let from = clamped(first), to = clamped(last), step = max(1, abs(to - from) / 256)
        return Array(stride(from: from, to: to, by: from <= to ? step : -step)) + [to]
    }

    public static func count(from first: Double?, to last: Double?, total: Int, at progress: Double) -> Int {
        let counts = counts(from: first, to: last, total: total)
        return counts[min(counts.count - 1, Int(max(0, min(1, progress)) * Double(counts.count)))]
    }
}
