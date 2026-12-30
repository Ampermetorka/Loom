import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

@MainActor final class LiveLinkStepsTests: XCTestCase {
    func testARepeatedOrEarlierTargetReplacesTheHistoryAndItStaysBounded() {
        var grid = MetalGlassSegmentedLens.FrameGrid(origin: 1, period: 0.01)
        grid.noteFrame(target: 1.03, timestamp: 1, period: 0.01)
        grid.noteFrame(target: 1.03, timestamp: 1.02, period: 0.01)
        XCTAssertEqual(grid.linkTimes, [1.02])
        grid.noteFrame(target: 1.02, timestamp: 1.01, period: 0.01)
        XCTAssertEqual(grid.known, [1.02])
        for i in 0..<2000 { grid.noteFrame(target: 2 + Double(i) * 0.01, timestamp: 1.99 + Double(i) * 0.01, period: 0.01) }
        XCTAssertEqual(grid.known.count, 512)
        XCTAssertEqual(grid.linkTimes.count, 512)
    }
}
