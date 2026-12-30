@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class RadialRingTests: XCTestCase {
    private let size = CGSize(width: 60, height: 60)

    func testTheHostTurnsTheRingWithoutTheScreen() throws {
        for (marks, wait) in [(", cutout: true)", 1.0 / 60), (").offset(y: 50)", nil), (", clockwise: false)", 1.0 / 60)] as [(String, Double?)] {
            let stage = try PaintStage("ZStack { RadialProgress(\"impossible\", progress: 0.3\(marks) }.frame(width: 60, height: 60)", size)
            stage.paper = .clear
            stage.frame(0)
            let before = try stage.shot(1.5), page = try XCTUnwrap(stage.screen.hostedPage)
            XCTAssertEqual(page.nextWake(includingParts: true), wait, marks)
            guard marks.contains("clockwise") else { continue }
            let step = try stage.nativePageStep()
            let moved = try paintedData(size) { _ in XCTAssertEqual(step(0.3), 1.0 / 60) }
            XCTAssertNotEqual(moved, before)
            XCTAssertEqual(moved, try stage.shot(1.8))
        }
    }
}
