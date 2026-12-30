@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ChartFrameTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 321, height: 201) }

    private func label(_ text: String, _ face: Face, width: Double = .infinity) throws -> CGSize {
        let size = try typesetter().line(text, face, Ink(0, 0, 0), width: width).size
        return CGSize(width: ceil(size.width + 2), height: ceil(size.height + 2))
    }

    private func centred(_ label: CGSize, in area: CGSize) -> CGRect {
        CGRect(origin: CGPoint(x: floor((area.width - label.width) * 0.5), y: floor((area.height - label.height) * 0.5)), size: label)
    }

    private func chips(_ widths: [CGFloat]) -> [CGRect] {
        widths.reduce(into: []) { $0.append(CGRect(x: $0.last.map { $0.maxX + 8 } ?? 16, y: 0, width: ceil($1 + 40), height: 30)) }
    }

    private func face(_ size: Double, _ weight: String) -> Face { Face(family: Palette.system, size: size, weight: Palette.weight(weight)) }

    private func pixels(_ source: String, in area: CGRect) throws -> [UInt8] {
        let picture = try XCTUnwrap(TestPNG.decode(pictureData(source, size, ["--scale", "1"])))
        return (Int(area.minY)..<Int(area.maxY)).flatMap { y in
            picture.rgba[(y * picture.width + Int(area.minX)) * 4..<(y * picture.width + Int(area.maxX)) * 4]
        }
    }

    private func assertDrawn(_ chart: String, as views: String, in area: CGRect, file: StaticString = #filePath, line: UInt = #line) throws {
        func page(_ views: String) -> String { "ZStack(alignment: .topLeading) { \(views) }.frame(width: 321, height: 201, alignment: .topLeading)" }
        XCTAssertEqual(area, area.integral, file: file, line: line)
        let expected = try pixels(page(views), in: area)
        XCTAssertNotEqual(expected, try pixels(page("Rect().frame(width: 1, height: 1)"), in: area), file: file, line: line)
        XCTAssertEqual(try pixels("\(chart).frame(width: 321, height: 201)", in: area), expected, file: file, line: line)
    }

    private func text(_ text: String, _ look: String, in frame: CGRect) -> String {
        "Text(\"\(text)\")\(look).offset(x: \(frame.minX + 0.5), y: \(frame.minY + 0.5))"
    }

    func testAnErrorIsDrawnOnWholePointsInTheMiddle() throws {
        let look = ".font(size: 13).color(\"secondary\")"
        let short = centred(try label("No data", face(13, "regular")), in: size).offsetBy(dx: 0, dy: 1)
        try assertDrawn("Chart(type: .line, series: [], x: [], loading: true, error: \"No data\")", as: text("No data", look, in: short), in: short)
        let words = "The numbers of this channel cannot be shown before it has one more subscriber"
        let long = centred(try label(words, face(13, "regular"), width: 287), in: size).offsetBy(dx: 0, dy: 1)
        try assertDrawn("Chart(type: .line, series: [], x: [], error: \"\(words)\")", as: text(words, look + ".lineLimit(1).frame(width: 287, alignment: .leading)", in: long), in: long)
    }

    func testATitleIsDrawnOnWholePointsInTheMiddle() throws {
        for title in ["Growth", "Growth of the channel"] {
            let frame = centred(try label(title, face(14, "bold")), in: CGSize(width: size.width, height: 40)).offsetBy(dx: 0, dy: -1)
            try assertDrawn("Chart(type: .line, series: [[\"id\": \"a\", \"name\": \"A\", \"values\": [1.0, 2.0]]], x: [1.0, 2.0], visible: [], title: \"\(title)\")", as: text(title, ".font(size: 14, weight: .bold)", in: frame), in: frame)
        }
    }

    func testTheZoomLabelIsDrawnInsideItsButton() throws {
        let title = "‹ Zoom Out", size = try label(title, face(12, "semibold"))
        let frame = CGRect(origin: CGPoint(x: 22, y: 7 + floor((26 - size.height) * 0.5)), size: size)
        try assertDrawn("Chart(type: .line, series: [[\"id\": \"a\", \"name\": \"A\", \"values\": [1.0, 2.0]]], x: [1.0, 2.0], visible: [], title: \" \", style: \"classic\", zoomable: true, zoomed: true)",
                        as: text(title, ".font(size: 12, weight: .semibold).color(\"accent\")", in: frame), in: frame)
    }

    func testTheNamesOfTheSeriesAreDrawnInsideTheirChips() throws {
        let chip = face(14, "medium"), type = try typesetter()
        let frames = chips(["Joined", "Left"].map { type.line($0, chip, Ink(0, 0, 0)).size.width })
        for (drawn, look) in zip(frames, [(title: "✓ Joined", isFilled: true), (title: "Left", isFilled: false)]) {
            let frame = centred(try label(look.title, chip), in: drawn.size).offsetBy(dx: drawn.minX, dy: drawn.minY)
            let ground = "Rect().fill(\"#34C759\").frame(width: \(drawn.width), height: 30).offset(x: \(drawn.minX), y: 0)"
            try assertDrawn("ChartLegend(series: [[\"id\": \"a\", \"name\": \"Joined\", \"color\": \"#34C759\"], [\"id\": \"b\", \"name\": \"Left\", \"color\": \"#34C759\"]], visible: [\"a\"], style: \"classic\")",
                            as: (look.isFilled ? ground + "\n" : "") + text(look.title, ".font(size: 14, weight: .medium).color(\"\(look.isFilled ? "#FFFFFF" : "#34C759")\")", in: frame), in: frame)
        }
    }

    func testTheRimOfAHiddenSeriesHasItsOwnOpacity() throws {
        try assertDrawn("ChartLegend(series: [[\"id\": \"a\", \"name\": \"Joined\", \"color\": \"#34C75980\"], [\"id\": \"b\", \"name\": \"Left\"]], visible: [\"b\"])",
                        as: "Rect().frame(width: 60, height: 30).border(\"#34C7598C\", 1).offset(x: 16, y: 0)", in: CGRect(x: 40, y: 0, width: 20, height: 3))
    }

    func testTheStripShadesWhatIsNotShownAndFramesWhatIs() throws {
        for (style, alpha, radius) in [("classic", 0.4, 6), ("glass", 0.64, 9)] {
            let strip = "ChartPreview(type: .line, series: [[\"id\": \"a\", \"name\": \"A\", \"values\": [1.0, 2.0]]], x: [1.0, 2.0], visible: [], range: [0.5, 1.0], style: \"\(style)\")"
            try assertDrawn(strip, as: "Rect().fill(\"track\").opacity(\(alpha)).frame(width: 100, height: 199).offset(x: 16, y: 1)", in: CGRect(x: 40, y: 20, width: 60, height: 10))
            try assertDrawn(strip, as: "Rect().frame(width: 144.5, height: 199).border(\"#CAD4DE\", 1.5).cornerRadius(\(radius)).offset(x: 160.5, y: 1)", in: CGRect(x: 200, y: 0, width: 80, height: 4))
        }
    }

    func testTheLoadingPictureShinesInItsMiddleWithoutMotion() throws {
        hold(LoomStandardLibrary.reduceMotionOverride, false) { LoomStandardLibrary.reduceMotionOverride = $0 }
        func picture(_ animated: Bool, _ time: Double) throws -> Data {
            let source = "Chart(type: .line, series: [], x: [], loading: true, skeletonSeries: 2, animated: \(animated)).frame(width: 321, height: 201)"
            let screen = try Screen(document: LoomCompiler.compile(source), title: "", size: size, state: [:])
            return try pictureData(screen, ["--scale", "1"], steps: [.wait(time)])
        }
        let still = try picture(false, 0.2)
        XCTAssertNotEqual(still, try picture(true, 0.2))
        XCTAssertNotEqual(still, try picture(true, 1.35))
    }
}
