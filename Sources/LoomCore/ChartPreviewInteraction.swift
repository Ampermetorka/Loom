import CLoomBridge
import Foundation

public enum ChartPreviewInteraction {
    static func pagedRange(index: Int, count: Int) -> ClosedRange<Double> {
        let page = loom_charts_page(Int64(index), max(0, count))
        return page.x...page.y
    }

    static func pagedIndex(center: Double, count: Int) -> Int {
        loom_charts_page_at(center, max(0, count))
    }
}
