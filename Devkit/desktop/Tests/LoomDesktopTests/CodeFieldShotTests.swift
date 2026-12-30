@testable import LoomRenderer
import LoomCore
import XCTest

final class CodeFieldShotTests: DesktopTextTestCase {
    private func stage(_ body: String, code: String = "4") throws -> PaintStage {
        try PaintStage("state code = \"\(code)\"\nZStack(alignment: .topLeading) { \(body) }", CGSize(width: 140, height: 80))
    }

    private func digit(_ text: String, ink: String = "text", rise: Double = 0, scale: Double = 1, opacity: Double = 1) -> String {
        "Text(\"\(text)\").font(size: 24, weight: .medium).monospaced().color(.\(ink)).offset(x: 13, y: \(7 + rise)).scale(\(scale)).opacity(\(opacity))"
    }

    private func cell(_ index: Int, top: Int = 0, _ digits: String...) -> String {
        """
        ZStack(alignment: .topLeading) {
            Rect().fill(.surface).frame(width: 40, height: 40).cornerRadius(10, curve: "continuous")
            \(digits.joined(separator: "\n"))
        }.offset(x: \(10 + index * 48), y: \(top))

        """
    }

    func testDigitsStandWhereTheRuleOfTheirCellsPlacesThem() throws {
        for (code, field, shapes) in [
            ("47", "CodeField(count: 2, code: $code)", cell(0, digit("4")) + cell(1, digit("7"))),
            ("4", "CodeField(count: 2, code: $code)", cell(0, digit("4")) + cell(1)),
            ("47", "CodeField(count: 2, code: $code).disabled(true)", cell(0, digit("4", ink: "secondary")) + cell(1, digit("7", ink: "secondary"))),
            ("47", "CodeField(count: 2, code: $code).frame(width: 108, height: 60)", cell(0, top: 10, digit("4")) + cell(1, top: 10, digit("7"))),
        ] {
            XCTAssertEqual(try stage(field, code: code).shot(), try stage(shapes).shot(), "\(field) \(code)")
        }
    }

    func testDigitsGrowAndShrinkAroundTheirOwnMiddle() throws {
        let later = 1.1, moving = try stage("CodeField(count: 2, code: $code)")
        moving.before = { [unowned moving] time in if time > 0 { moving.session.runtime.set("code", .string("7")) } }
        let leaving = digit("4", rise: 0, scale: 0.32220324444681336, opacity: 0.3153568125725388)
        let entering = digit("7", rise: 1.576784062862694, scale: 1.0244930882278218, opacity: 0.6846431874274612)
        XCTAssertEqual(try moving.shot(0, 1, later), try stage(cell(0, leaving, entering) + cell(1)).shot())
    }
}
