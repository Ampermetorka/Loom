import XCTest
import LoomCompiler
import LoomCore
import LoomUI
@_spi(LoomDesktop) @testable import LoomRenderer

@MainActor
final class ResizeTests: DesktopStageTextTestCase {
    private func resized() throws -> (view: LoomView, screen: Screen) {
        let source = "state dim = 1.0\nRect().frame(maxWidth: .infinity, maxHeight: .infinity).opacity(dim).id(\"fill\")"
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 200, height: 100))
        let screen = try XCTUnwrap(view.surface as? Screen)
        screen.frame(view.frame.size, scale: 1, time: 0)
        view.frame = CGRect(x: 0, y: 0, width: 200, height: 80)
        return (view, screen)
    }

    func testAPageReadBeforeItsNextFrameKeepsTheNewSize() throws {
        let (view, screen) = try resized()
        screen.wakeForReading()
        XCTAssertEqual(view.element(id: "fill")?.frame.height, 80)
    }

    func testAPageFollowedBeforeItsNextFrameUsesTheNewSize() throws {
        let (view, screen) = try resized()
        let page = try XCTUnwrap(screen.hostedPage)
        screen.runtime.set("dim", .double(0.5))
        page.follow()
        XCTAssertEqual(page.surface?.size, view.frame.size)
    }
}
