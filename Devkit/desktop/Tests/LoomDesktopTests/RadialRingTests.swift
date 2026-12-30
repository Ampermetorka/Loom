@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class RadialRingTests: XCTestCase {
    private let size = CGSize(width: 60, height: 60)

    func testTheHostTurnsTheRingWithoutTheScreen() throws {
        hold(RenderWindows.parts, [:]) { RenderWindows.parts = $0 }
        for (marks, wait) in [(", cutout: true)", 1.0 / 60), (").offset(y: 50)", nil), (", clockwise: false)", nil)] as [(String, Double?)] {
            let stage = try PaintStage("ZStack { RadialProgress(\"impossible\", progress: 0.3\(marks) }.frame(width: 60, height: 60)", size, paper: .clear)
            stage.frame(0)
            let before = try stage.shot(1.5), step = RenderWindows.parts.values.first?.values.first
            XCTAssertEqual([stage.painter.wake, stage.painter.paced], [nil, wait], marks)
            XCTAssertEqual(step != nil, marks.contains("clockwise"), marks)
            guard let step else { continue }
            let moved = try paintedData(size) { _ in XCTAssertEqual(step(0.3), 1.0 / 60) }
            XCTAssertNotEqual(moved, before)
            XCTAssertEqual(moved, try stage.shot(1.8))
        }
    }
}
