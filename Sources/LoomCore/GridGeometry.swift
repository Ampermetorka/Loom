import LoomGeometry

public struct GridGeometry: Equatable {
    public var columns: Int
    public var cellWidth: CGFloat
    public var spacing, rowSpacing: CGFloat
    public var width, cellHeight: CGFloat
}

extension Element {
    @inline(__always)
    public var isLazyGrid: Bool { gridGeometry != nil && isLazy }

    public func gridSectionStart(_ i: Int) -> (start: Int, header: Bool) {
        guard let s = sectionRows, !s.isEmpty else { return (0, false) }
        let a = s.prefixEnd { $0 <= i }
        guard a > 0 else { return (0, false) }
        let h = s[a - 1]
        return h == i ? (i, true) : (h + 1, false)
    }

    public func gridRowStart(_ i: Int) -> Int {
        guard let g = gridGeometry else { return i }
        let (start, header) = gridSectionStart(i)
        return header ? i : start + (i - start) / g.columns * g.columns
    }
}
