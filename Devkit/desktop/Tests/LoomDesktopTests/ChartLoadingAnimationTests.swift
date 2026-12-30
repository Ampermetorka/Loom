@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ChartLoadingAnimationTests: ScreenTestCase {
    func testLoadingChartStopsRequestingFramesWhileMotionIsReduced() throws {
        hold(LoomStandardLibrary.reduceMotionOverride, false) { LoomStandardLibrary.reduceMotionOverride = $0 }

        let size = CGSize(width: 400, height: 340)
        let screen = try make("""
        VStack { Chart(type: .line, series: [], x: [], loading: true, animated: true).fillWidth() }
        """, size: size)
        func nextFrame(at time: Double) -> Double? {
            screen.frame(size, scale: 1, time: time)
            return screen.hostedPage?.nextWake(includingParts: true)
        }

        XCTAssertEqual(nextFrame(at: 0), 1.0 / 60)
        LoomStandardLibrary.reduceMotionOverride = true
        XCTAssertNil(nextFrame(at: 0.1))
        XCTAssertNil(nextFrame(at: 0.2))
        LoomStandardLibrary.reduceMotionOverride = false
        XCTAssertEqual(nextFrame(at: 0.3), 1.0 / 60)
    }
}
