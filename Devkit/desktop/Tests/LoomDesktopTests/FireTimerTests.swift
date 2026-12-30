@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class FireTimerTests: XCTestCase {
    private let size = CGSize(width: 50, height: 50)
    private var wall = 1000.0

    func testTheHostBurnsTheTimerWithoutTheScreen() throws {
        hold(GlassHost.capturing, true) { GlassHost.capturing = $0 }
        for arguments in ["", ", disc: 36, colors: [\"#00ff00\", \"#ff0000\"]", ", sparksWhilePaused: true", ", paused: true, sparksWhilePaused: true"] {
            let stages = try (0..<2).map { _ in try PaintStage("FireTimer(deadline: 1010, timeout: 20\(arguments)).onChange { }", size, paper: .clear) }
            stages.forEach { stage in stage.painter.wall = { [unowned self] in wall } }
            wall = 1001
            _ = try stages.map { try $0.shot(1) }
            let step = try stages[1].nativePageStep()
            for time in [1.1, 1.2, 5, 8.9] {
                wall = 1000 + time
                XCTAssertEqual(try paintedData(size) { _ in XCTAssertEqual(step(time - 1), 1.0 / 60) }, try stages[0].shot(time), "\(arguments) \(time)")
            }
        }
    }
}
