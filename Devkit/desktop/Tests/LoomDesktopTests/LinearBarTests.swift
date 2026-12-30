@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class LinearBarTests: XCTestCase {
    private let size = CGSize(width: 200, height: 40)

    private func open(_ slider: String, state: String = "", rightToLeft: Bool = false) throws -> Screen {
        let screen = try Screen(document: LoomCompiler.compile("""
        state at = 0.25
        \(state)
        VStack(spacing: 0) { \(slider).frame(width: 200, height: 40).id("bar").onChange { at = newValue; emit("change", newValue) } }
        """), title: "", size: size, state: [:], rightToLeft: rightToLeft)
        screen.clock.uptime = { 1000 }
        draw(screen)
        return screen
    }

    private func bar(_ options: String, _ modifiers: String = "") -> String { "Slider(at, min: 0, max: 1, lineWidth: 4).linear(\(options))\(modifiers)" }

    private func draw(_ screen: Screen, at time: Double = 0, scale: Double = 1) { screen.frame(size, scale: scale, time: time) }

    private func slider(_ screen: Screen) throws -> Element {
        var sliders: [Element] = []
        screen.change(0) { $0.root.forEachDescendant { if $0.kind == .slider { sliders.append($0) } } }
        XCTAssertEqual(sliders.count, 1)
        return try XCTUnwrap(sliders.first)
    }

    func testTheScrubberArrivesBeforeASlowBar() throws {
        let screen = try open(bar("[\"scrubber\": \"dot\"]")), bar = LinearBar(), curve = LoomCurve(kind: .timing("linear"), duration: 1, delay: 0)
        func show(_ turn: Int, at time: Double, on screen: Screen, width: CGFloat = 200) throws -> [CGFloat] {
            let parts = try bar.show(slider(screen), scrubbed: nil, in: CGRect(x: 0, y: 0, width: width, height: 40), scale: 1, visible: true, curve: curve, turn: turn, at: time, media: 0, size: { _ in CGSize(width: 12, height: 12) })
            return [parts.progress.width, parts.scrubber?.minX ?? -1].map { $0.rounded() }
        }
        XCTAssertEqual(try show(1, at: 0, on: screen), [50, 44])
        screen.show(["at": 0.75])
        draw(screen)
        XCTAssertEqual(try show(2, at: 0, on: screen), [50, 44])
        XCTAssertEqual(try show(3, at: 0.105, on: screen), [60, 97])
        XCTAssertEqual(try show(4, at: 0.205, on: screen), [70, 144])
        XCTAssertEqual(try show(5, at: 1, on: screen), [150, 144])
        XCTAssertEqual(try show(6, at: 1, on: screen, width: 199), [149, 143])
        XCTAssertNil(bar.wait)
        let another = try open(self.bar("[\"scrubber\": \"dot\"]"))
        XCTAssertEqual(try show(7, at: 1, on: another), [50, 44])
        XCTAssertNil(bar.wait)
    }
}
