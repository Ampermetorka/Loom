@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class ShaderFillTests: XCTestCase {
    func testShaderFillAnchorsToMediaTime() throws {
        let stage = try PaintStage("""
        MetalView("blob", animated: true, clock: ["since": 100, "from": 3, "speed": 0])
            .frame(width: 60, height: 60).id("fill")
        """, CGSize(width: 200, height: 200), paper: .clear, trust: .app)
        for (time, media, expected) in [(1.0, 99.0, 3.0), (2, 101.5, 4.5)] {
            stage.screen.runtime.windowClock?.media = { media }
            XCTAssertNotNil(stage.frame(time))
            var sample = try XCTUnwrap(stage.screen.hostedPage?.observe([.string("shaderSeconds"), .string("fill")]))
            XCTAssertEqual(try XCTUnwrap(sample.double()), expected, accuracy: 1e-9)
        }
    }
}
