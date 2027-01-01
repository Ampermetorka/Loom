import Foundation

public struct PreviewSheetLayout {
    public struct Pixels: Equatable {
        public let width: Int, height: Int
        public var count: Int { width * height }
        public init(width: Int, height: Int) { (self.width, self.height) = (width, height) }
    }

    public let width: Int, height: Int
    private let columns: Int64, cellWidth: Int64, cellHeight: Int64
    private let tiles: [Pixels]

    public init?(_ tiles: [Pixels]) {
        guard let widest = tiles.map({ Int64($0.width) }).max(), let tallest = tiles.map({ Int64($0.height) }).max() else { return nil }
        let count = Int64(tiles.count), columns: Int64 = count == 4 ? 2 : min(count, 3), rows = (count - 1) / columns + 1
        let cellWidth = min(max(widest, 290), 520), cellHeight = min(tallest, 760)
        let (span, o1) = rows.multipliedReportingOverflow(by: cellHeight + 50), (total, o2) = span.addingReportingOverflow(12)
        guard !o1, !o2, !total.subtractingReportingOverflow(40).overflow, let w = Int(exactly: columns * (cellWidth + 16) + 16), let h = Int(exactly: total) else { return nil }
        (width, height, self.columns, self.cellWidth, self.cellHeight, self.tiles) = (w, h, columns, cellWidth, cellHeight, tiles)
    }

    private func origin(_ index: Int, inset: Int64) -> (Int64, Int64)? {
        let i = Int64(index), (step, o0) = cellHeight.addingReportingOverflow(50), (offset, o1) = (i / columns).multipliedReportingOverflow(by: step)
        let (base, o2) = Int64(height).subtractingReportingOverflow(offset), (y, o3) = base.subtractingReportingOverflow(inset)
        return o0 || o1 || o2 || o3 ? nil : (16 + i % columns * (cellWidth + 16), y)
    }

    public func label(_ index: Int) -> CGRect { origin(index, inset: 31).map { CGRect(x: Double($0.0), y: Double($0.1), width: Double(cellWidth), height: 18) } ?? .zero }
    public func topDownLabel(_ index: Int) -> CGRect { topDown(label(index)) }
    public func topDownPicture(_ index: Int) -> CGRect { topDown(picture(index)) }
    private func topDown(_ r: CGRect) -> CGRect { CGRect(x: r.minX, y: Double(height) - r.maxY, width: r.width, height: r.height) }

    public func picture(_ index: Int) -> CGRect {
        guard let (x, top) = origin(index, inset: 40) else { return .zero }
        let cw = Double(cellWidth), tw = Double(tiles[index].width), th = Double(tiles[index].height)
        let scale = Double.minimum(Double.minimum(cw / tw, Double(cellHeight) / th), 1), w = tw * scale, h = th * scale
        return CGRect(x: Double(x) + (cw - w) / 2, y: Double(top) - h, width: w, height: h)
    }

    public static func fits(_ size: CGSize, scale: CGFloat, after tiles: [Pixels]) -> Bool {
        let area = Double(size.width) * Double(size.height) * Double(scale) * Double(scale), used = Int64(tiles.reduce(0) { $0 + $1.count })
        return area.isFinite && area > 0 && area <= Double(used < 16_000_000 - Int64.max ? .max : 16_000_000 - used)
    }
}
