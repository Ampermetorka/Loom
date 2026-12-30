@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class BlendTests: XCTestCase {
    func testUnsupportedBlendSkipsTheCanvasCaptureBody() throws {
        let root = try XCTUnwrap(LoomTestPage(document: LoomCompiler.compile("Rect()")).root)
        let blend = try XCTUnwrap(Blend("multiply"))
        let size = CGSize(width: 40, height: 40)
        _ = try paintedData(size) { _ in
            var blendCalls = 0
            var fadeCalls = 0
            let canvas = Canvas(alpha: 0.5, supportsBlendCapture: false)
            XCTAssertFalse(canvas.mixed(root, blend) { _ in
                blendCalls += 1
                return true
            })
            XCTAssertTrue(canvas.faded { inner in
                fadeCalls += 1
                inner.fill(CGRect(x: 8, y: 8, width: 20, height: 20), Ink(rgb: 0xff0000))
                inner.fill(CGRect(x: 12, y: 12, width: 20, height: 20), Ink(rgb: 0x00ff00))
                return true
            })
            XCTAssertEqual(blendCalls, 0)
            XCTAssertEqual(fadeCalls, 1)
        }
    }
}
