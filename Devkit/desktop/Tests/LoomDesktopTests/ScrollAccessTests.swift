@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ScrollAccessTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 200, height: 100) }
    override var holdsClock: Bool { true }

    private let tall = #"ScrollView { VStack(spacing: 0) { Text("First").frame(width: 100, height: 40); Rect().frame(width: 100, height: 600) } }.frame(width: 200, height: 100)"#

    private func bars(_ screen: Screen) -> [Access.Node] { screen.accessNodes().filter { $0.role == .scrollBar } }

    func testAListHitAndTheNextFrameShareGeometryUntilMotionChanges() throws {
        hold(RustHostedPage.isOn, true) { RustHostedPage.isOn = $0 }
        let screen = try open("""
        state count = 40
        ScrollView { List(spacing: 0) { for row in range(count) key row {
            Rect().fillWidth().frame(height: 50).id("item-\\(row)")
        }.rowHeight(50) } }.fillWidth().fillHeight()
        """)
        let page = try XCTUnwrap(screen.hostedPage)
        let point = CGPoint(x: 30, y: 25)
        for step in 1...3 {
            let reads = screen.runtime.stats.treeReads
            XCTAssertTrue(page.readMotion())
            XCTAssertTrue(page.framesCurrent)
            XCTAssertEqual(screen.runtime.stats.treeReads, reads)
            screen.runtime.set("count", .int(40 + step))
            page.follow()
            XCTAssertFalse(page.framesCurrent)
            XCTAssertTrue(page.holdsLists)
            XCTAssertNotNil(screen.hit(point) { $0.kind.isScroll })
            XCTAssertTrue(page.framesCurrent)
            screen.frame(size, scale: 1, time: Double(step) / 60)
            XCTAssertTrue(page.framesCurrent)
        }
    }

    func testAnAccessibleGlideSurvivesAHostedSlotFrame() throws {
        let screen = try open(tall)
        let bar = try XCTUnwrap(bars(screen).first)
        screen.perform(bar, .edit, value: 20, text: "")
        let page = try XCTUnwrap(screen.hostedPage)
        page.isAwake = true
        XCTAssertTrue(page.advanceSlots(at: screen.clock.now + 0.016))
        XCTAssertTrue(page.isMoving)
        XCTAssertTrue(page.settle())
        XCTAssertTrue(page.isMoving)
    }
}
