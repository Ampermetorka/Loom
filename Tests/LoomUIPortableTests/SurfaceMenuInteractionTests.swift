import Foundation
import LoomCore
import XCTest

final class SurfaceMenuInteractionTests: XCTestCase {
    private let source = CGRect(x: 314, y: 278, width: 54, height: 54), destination = CGRect(x: 118, y: 278, width: 250, height: 230)

    func testADragFromTheButtonReachesARowAndItsFrame() {
        let row = CGPoint(x: 240, y: 370)
        var menu = LoomSurfaceMenu(source: source, destination: destination, destinationRadius: 32, rowCount: 5)
        menu.pointerDown(at: CGPoint(x: 341, y: 305))
        menu.advance(by: 0.5)
        XCTAssertNil(menu.highlightedRow)
        menu.pointerMoved(to: row)
        menu.advance(by: 3)
        XCTAssertEqual(menu.highlightedRow, 2)
        let frame = menu.frame
        XCTAssertEqual(frame.highlight.minY, 94, accuracy: 0.01)
        XCTAssertEqual(frame.highlightOpacity, 1, accuracy: 0.01)
        XCTAssertEqual([frame.menuOpacity, frame.sourceOpacity, frame.captionOpacity], [1, 1, 0])
        XCTAssertTrue(frame.showsMenu && !frame.showsSource)
        menu.pointerUp(at: row)
        XCTAssertEqual(menu.takeEvents(), [.opened, .selected(2), .dismissed])
        menu.toggle()
        menu.dismiss()
        XCTAssertEqual(menu.takeEvents(), [.opened, .dismissed])
        menu.advance(by: 3)
        XCTAssertTrue(menu.isAtRest)
        XCTAssertEqual(menu.frame.morph.source.size.width, 54, accuracy: 0.01)
    }

    func testTheTouchGlowReachesTheFrame() {
        var menu = LoomSurfaceMenu(source: source, destination: destination, destinationRadius: 32, rowCount: 5, presented: true)
        menu.pointerDown(at: CGPoint(x: 243, y: 393))
        menu.advance(by: 0.1)
        menu.pointerMoved(to: CGPoint(x: 243, y: 404))
        menu.advance(by: 3)
        XCTAssertEqual(menu.frame.touchGlowSize, 320, accuracy: 0.5)
        XCTAssertEqual(menu.frame.touchGlowOpacity, 0.25, accuracy: 0.005)
    }

    func testSamplingACopyDoesNotAdvanceOrReconfigureTheLiveMenu() {
        var live = LoomSurfaceMenu(source: source, destination: destination, destinationRadius: 32, rowCount: 5)
        live.open()
        var sample = live
        sample.advance(by: 0.4)
        sample.select(2)
        XCTAssertTrue(live.isPresented)
        XCTAssertEqual(live.time, 0)
        XCTAssertEqual(live.takeEvents(), [.opened])
        XCTAssertEqual(sample.takeEvents(), [.opened, .selected(2), .dismissed])
        var other = live
        other.settings.rowHeight = 20
        let point = CGPoint(x: 150, y: 340)
        XCTAssertEqual(other.row(at: point), 2)
        XCTAssertEqual(live.row(at: point), 1)
    }
}
