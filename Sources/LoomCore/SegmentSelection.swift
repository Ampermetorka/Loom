public enum LoomSegmentSelection {
    public static func allowsNone(_ value: Double, overlapping: Bool) -> Bool { overlapping || value == -1 }

    public static func index(of value: Double, count: Int, overlapping: Bool) -> Int? {
        allowsNone(value, overlapping: overlapping) ? exactIndex(of: value, count: count) : nearestIndex(of: value, count: count)
    }

    static func exactIndex(of value: Double, count: Int) -> Int? {
        Int(exactly: value.rounded(.towardZero)).flatMap { $0 >= 0 && $0 < count ? $0 : nil }
    }

    public static func nearestIndex(of value: Double, count: Int) -> Int? {
        guard !value.isNaN, count > 0 else { return nil }
        let last = count - 1
        return value >= Double(last) ? last : Int(max(0, value))
    }
}
