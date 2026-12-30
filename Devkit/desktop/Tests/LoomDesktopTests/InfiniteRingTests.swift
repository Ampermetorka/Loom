@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class InfiniteRingTests: XCTestCase {
    private let frame = 1.0 / 60

    private func stage(_ rings: String...) throws -> PaintStage {
        try PaintStage("state progress = nil\nZStack(alignment: .topLeading) { \(rings.joined(separator: "; ")) }.frame(width: 100, height: 100)", CGSize(width: 100, height: 100))
    }

    private func ring(_ progress: String, _ arguments: String = ", lineWidth: 8", width: Int = 100, height: Int = 100) -> String {
        "InfiniteProgress(\(progress)\(arguments)).color(\"#ff0000\").frame(width: \(width), height: \(height))"
    }

    private func isRed(_ picture: TestPNG.Picture, _ x: Double, _ y: Double) -> Bool {
        let color = picture.rgb(Int(x), Int(y))
        return color.r > 150 && color.g < 110 && color.b < 110
    }

    private func arc(_ picture: Data, center: CGPoint = CGPoint(x: 50, y: 50), radius: Double = 46, width: Double = 8) throws -> (from: Double, length: Double) {
        let picture = try XCTUnwrap(TestPNG.decode(picture))
        let red = (0..<720).map { step in
            let angle = (Double(step) / 2 - 90) * .pi / 180
            return isRed(picture, Double(center.x) + cos(angle) * radius, Double(center.y) + sin(angle) * radius)
        }
        guard let gap = red.firstIndex(of: false) else { return (0, 360) }
        guard let first = (gap..<gap + 720).first(where: { red[$0 % 720] }) else { return (0, 0) }
        let cap = asin(width / 4 / radius) * 360 / .pi
        return ((Double(first) / 2 + cap).truncatingRemainder(dividingBy: 360), Double(red.filter { $0 }.count) / 2 - 2 * cap)
    }

    private func check(_ shown: (from: Double, length: Double), _ from: Double, _ length: Double, _ message: String, within slack: Double = 3, line: UInt = #line) {
        XCTAssertEqual(shown.from, from, accuracy: slack, message, line: line)
        XCTAssertEqual(shown.length, length, accuracy: slack * 2, message, line: line)
    }

    func testTheHostTurnsTheRingWithoutTheScreen() throws {
        hold(RenderWindows.parts, [:]) { RenderWindows.parts = $0 }
        let stage = try stage(ring("nil"))
        _ = try stage.shot(0, 0.6)
        XCTAssertEqual([stage.painter.wake, stage.painter.paced], [nil, nil])
        let step = try XCTUnwrap(RenderWindows.parts.values.first?.max { $0.key < $1.key }?.value)
        check(try arc(try paintedData(stage.size) { _ in XCTAssertEqual(step(0.3), self.frame) }), 69, 194.9, "0.3 seconds later")
    }
}
