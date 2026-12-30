@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class SpinnerTests: XCTestCase {
    private func wake(_ source: String) throws -> Double? {
        let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: CGSize(width: 100, height: 100), state: [:])
        screen.frame(CGSize(width: 100, height: 100), scale: 1, time: 0.025)
        return screen.painter.wake
    }

    func testTheHostTurnsAVisibleSpinnerWithoutTheScreen() throws {
        XCTAssertNil(try wake("Spinner().frame(width: 20, height: 20)"))
    }

    func testASpinnerThatIsPartOfAPictureSchedulesTwentyFiveFramesPerSecond() throws {
        XCTAssertEqual(try XCTUnwrap(try wake("Spinner().frame(width: 20, height: 20).blur(3)")), 0.015, accuracy: 0.0001)
    }
}
