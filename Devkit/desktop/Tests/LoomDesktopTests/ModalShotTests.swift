#if LOOM_CAPTURE
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
@testable import LoomNavigation
import LoomUI
import XCTest

final class ModalShotTests: XCTestCase {
    private let size = CGSize(width: 240, height: 160)
    private var wasDrawing = false
    private var time = 0.0
    private lazy var window = LoomPresentedWindow(size: size)

    override func setUp() {
        super.setUp()
        time = max(LoomHostClock.now, LoomHostMotion.latest) + 100
        wasDrawing = Desktop.drawsFrames
        DesktopStage.install()
        LoomHostMotion.now = { [unowned self] in time }
    }

    override func tearDown() {
        LoomHostMotion.advance(to: time + 10)
        Desktop.leaveStage()
        Desktop.drawsFrames = wasDrawing
        super.tearDown()
    }

    private func capture() throws -> TestPNG.Picture { try XCTUnwrap(TestPNG.decode(captureData(size, 2))) }

    private func page(_ source: String, _ frame: CGRect) throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source), theme: .light, frame: frame, trust: .app)
    }

    func testTheShadowOfANoticeStandsOutsideItsView() throws {
        let stage = try DesktopStage(window, title: "Notice"), behind = try page("Rect().fill(\"#FFFFFF\").fillWidth().fillHeight()", window.root.bounds)
        stage.show()
        window.root.addSubview(behind)
        let notice = try page("Rect().fill(\"#FFFFFF\").fillWidth().fillHeight().cornerRadius(20).shadow(color: \"#000000\", radius: 8, x: 0, y: 0, opacity: 1)", CGRect(x: 100, y: 60, width: 40, height: 40))
        window.root.addSubview(notice)
        for masks in [true, false] {
            notice.masksToBounds = masks
            time += 1
            let shown = try capture(), sides = [(120, 57), (120, 103), (97, 80), (143, 80)].map { shown.rgb($0 * 2, $1 * 2).r }
            XCTAssertTrue(sides.allSatisfy { ($0 == 255) == masks }, "\(sides)")
            let still = try XCTUnwrap(stage.screen.picture(of: stage.screen.runtime.root, scale: 1))
            XCTAssertEqual(still.pixels[57 * still.bytesPerRow + 120 * 4] == 255, masks)
            XCTAssertTrue(shown.rgb(20, 20) == (255, 255, 255) && shown.rgb(240, 160) == (255, 255, 255))
            XCTAssertTrue(stage.screen.child(CGPoint(x: 120, y: 103)) === behind.surface && stage.screen.child(CGPoint(x: 120, y: 80)) === notice.surface)
        }
    }
}
#endif
