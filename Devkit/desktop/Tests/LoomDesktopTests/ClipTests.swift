@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class ClipTests: XCTestCase {
    private func inked(_ view: String, where isCounted: (CGPoint) -> Bool) throws -> [CGPoint] {
        let picture = try XCTUnwrap(TestPNG.decode(try PaintStage("state level = 0.5\nZStack { \(view) }.frame(width: 100, height: 100)", CGSize(width: 100, height: 100)).shot()))
        let empty = picture.rgb(0, 0)
        var found: [CGPoint] = []
        for y in 0..<100 {
            for x in 0..<100 where picture.rgb(x, y) != empty {
                let place = CGPoint(x: Double(x) + 0.5, y: Double(y) + 0.5)
                if isCounted(place) { found.append(place) }
            }
        }
        return found
    }

    func testAViewWithoutChildrenIsCutByItsOwnRoundClip() throws {
        let drawing = "Svg(\"\"\"<svg viewBox=\"0 0 10 10\"><rect width='10' height='10' fill='#ff0000'/></svg>\"\"\")"
        let plain = drawing + ".frame(width: 60, height: 60)", padded = drawing + ".padding(20).frame(width: 100, height: 100)"
        let text = "Text(\"M\").font(size: 100).foreground(\"#ff0000\").frame(width: 60, height: 60)"
        let views: [(String, String)] = [("drawing", plain), ("padded drawing", padded), ("text", text)]
        for (name, view) in views {
            func outside(_ p: CGPoint) -> Bool { hypot(p.x - 50, p.y - 50) > 31 }
            func inside(_ p: CGPoint) -> Bool { hypot(p.x - 50, p.y - 50) < 29 }
            let round = view + ".cornerRadius(30).clip()"
            XCTAssertFalse(try inked(view, where: outside).isEmpty, name)
            XCTAssertTrue(try inked(round, where: outside).isEmpty, name)
            XCTAssertFalse(try inked(round, where: inside).isEmpty, name)
            XCTAssertEqual(try inked(round, where: inside), try inked(view, where: inside), name)
        }
    }

    func testACornerRadiusRoundsOnlyWhatLoomUIRounds() throws {
        func ink(_ view: String) throws -> [CGPoint] { try inked(view) { _ in true } }
        let slider = "Slider(value: $level, lineWidth: 30).linear(\"accent\").frame(width: 80, height: 30)", divider = "Divider().frame(width: 80, height: 40)"
        let picker = "ColorPicker(color: \"#2481cc\").frame(width: 80, height: 80)"
        let views: [(String, String)] = [("slider", slider), ("divider", divider), ("color picker", picker)]
        for (name, view) in views {
            let whole = try ink(view)
            XCTAssertFalse(whole.isEmpty, name)
            XCTAssertEqual(try ink(view + ".cornerRadius(15).clip()"), whole, name)
        }
        XCTAssertLessThan(try ink(divider + ".cornerRadius(topLeading: 15).clip()").count, try ink(divider).count)
    }
}
