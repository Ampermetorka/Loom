import Foundation

public enum ChartPiePlot {
    public struct Label: Equatable {
        public let text: String
        public let fontSize: CGFloat
        public let center: CGPoint

        public func origin(size: CGSize) -> CGPoint {
            CGPoint(x: center.x - size.width / 2, y: center.y - size.height / 2)
        }
    }

    public static func slices(data: ChartData, zoom: ChartPieZoom?, visible: [Bool], weights: [Double], range: ClosedRange<Double>) -> [ChartPieSlice] {
        ChartMath.pieSlices(data: zoom?.data ?? data, visible: visible, weights: weights, range: range, selectedIndex: zoom?.selectedIndex)
    }
}
