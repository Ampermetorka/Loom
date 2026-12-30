import Foundation
@testable import LoomCore
import XCTest

final class ChartInteractiveModelTests: XCTestCase {
    func testVisibilityAndMotionOnReconfigure() {
        let data = ChartData(x: [1], series: ["a", "b"].map { ChartSeries(id: $0, name: $0, color: nil, darkColor: nil, values: [1]) })
        var ids: [String]?
        XCTAssertEqual(ChartInteractiveModel.applyInteractiveVisible(["b"], overrideIDs: &ids, series: data.series), [false, true])
        var loading = ChartOptions(), motion = ChartMotion()
        loading.loading = true
        func configure(_ next: ChartData) -> ChartInteractiveModel {
            ChartInteractiveModel(data: data, type: .line, options: loading, nextData: next, nextType: .line,
                                  nextOptions: ChartOptions(), rendered: true, reduceMotion: false, overrideIDs: &ids)
        }
        let change = configure(data)
        XCTAssertTrue(change.reveal)
        XCTAssertEqual(ChartInteractiveModel.visibility(.null, overrideIDs: ids, series: data.series), [false, true])
        XCTAssertEqual(ChartInteractiveModel.visibility(["a"], overrideIDs: ids, series: data.series), [true, false])
        change.configureMotion(&motion, previous: 0...1, target: 0...0.5, pie: false)
        XCTAssertEqual(motion.range, 0...1)
        configure(.empty).configureMotion(&motion, previous: 0...1, target: 0...0.5, pie: false)
        XCTAssertNil(ids)
        XCTAssertNil(motion.range)
    }
}
