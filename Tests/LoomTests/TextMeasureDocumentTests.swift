#if canImport(AppKit)
import AppKit
import Foundation
@testable import LoomCore
import LoomTools
import XCTest

final class TextMeasureDocumentTests: XCTestCase {
    func testOutlineCentresInkUsingTheNativeAdvanceIncludingTrailingSpaces() throws {
        let font = LoomFont.monospacedSystemFont(ofSize: 17.5, weight: .regular)
        func advance(_ text: String) -> CGFloat {
            (text as NSString).size(withAttributes: [.font: font]).width
        }
        for text in ["8", "8   ", "office", "e\u{301}", "مرحبا", "A🙂"] {
            XCTAssertEqual(LoomTypesetter.Text(text, font: font).size.width, advance(text), accuracy: 0.0001, text)
        }
        let plain = try XCTUnwrap(LoomTextMeasure.outline("8", font: font, scale: 2))
        let padded = try XCTUnwrap(LoomTextMeasure.outline("8   ", font: font, scale: 2))
        let shift = (advance("8   ") - advance("8")) / 2
        XCTAssertGreaterThan(shift, 0)
        XCTAssertEqual(padded.path.boundingBoxOfPath.minX, plain.path.boundingBoxOfPath.minX - shift, accuracy: 0.0001)
    }

    func testEvictionKeepsRecentMeasurementsAndCoalescesConcurrentMisses() {
        var cache = LoomTextMeasure.MeasureCache<String, [Double]>(limit: 2)
        cache.insert([1], for: "a")
        cache.insert([2], for: "b")
        cache.insert([3], for: "b")
        XCTAssertEqual(cache["a"], [1])
        cache.insert([4], for: "c")
        XCTAssertNil(cache["a"])
        XCTAssertEqual(cache["b"], [3])
        cache.insert([5], for: "d")
        XCTAssertNil(cache["b"])
        XCTAssertEqual(cache["c"], [4])
        XCTAssertEqual(cache["d"], [5])
    }

    func testTestBlocksMeasureTextWithTheSameShaping() throws {
        let folder = try temporaryFolder()
        let drawn = NSAttributedString(string: "Sample Contact ", attributes: [.font: NSFont.systemFont(ofSize: 13)]).size()
        let expected = LoomTextMeasure.measure("Sample Contact", font: .record(["size": .int(26), "weight": .string("medium")]), maxWidth: .int(300), lineLimit: nil)
        let wrapped = LoomTextMeasure.measure("Anna-Maria Kowalski-Brandt von Hohenberg", font: .int(13), maxWidth: .int(100), lineLimit: .int(2))
        try """
        import text
        VStack {
            let size = text.measure("Sample Contact", ["size": 26, "weight": "medium"], 300)
            Text(str(text.drawingSize("Sample Contact ", 13)[0])).id("drawn")
            Text(str(text.drawingSize("Sample Contact ", 13)[0] > text.drawingSize("Sample Contact", 13)[0])).id("spaces")
            Text(str(text.containerSize("Sample Contact ", 13)[0] > text.drawingSize("Sample Contact ", 13)[0])).id("padded")
            Text(str(size[0])).id("w")
            Text(str(size[1])).id("h")
            Text(str(text.measure("Anna-Maria Kowalski-Brandt von Hohenberg", 13, 100, 2)[2])).id("n")
            Text(str(text.measure("", 13)[0])).id("empty")
        }
        """.write(to: folder.appendingPathComponent("measure.loom"), atomically: true, encoding: .utf8)
        try """
        test "measures like the renderer" {
            expect(element("drawn").text == "\(Value.double(drawn.width).text)")
            expect(element("spaces").text == "true")
            expect(element("padded").text == "true")
            expect(element("w").text == "\(Value.double(expected[0]).text)")
            expect(element("h").text == "\(Value.double(expected[1]).text)")
            expect(element("n").text == "\(Int(wrapped[2]))")
            expect(element("empty").text == "0")
        }
        """.write(to: folder.appendingPathComponent("measure.test.loom"), atomically: true, encoding: .utf8)
        XCTAssertEqual(wrapped[2], 2)
        let result = try LoomDeveloperTools().test(folder.appendingPathComponent("measure.loom"))
        XCTAssertEqual(result.failed, 0, result.summary)
        XCTAssertEqual(result.passed, 1, result.summary)
    }
}
#endif
