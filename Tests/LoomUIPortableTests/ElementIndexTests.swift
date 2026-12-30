import Foundation
@testable import LoomUI
import XCTest

final class ElementIndexTests: XCTestCase {
    func testLayoutRules() throws {
        let rows: [[String: Any]] = [
            ["kind": "vstack", "depth": 0, "frame": [0, 0, 100, 80], "layout": ["align": "leading", "spacing": 13] as [String: Any], "visible": true],
            ["kind": "text", "depth": 1, "frame": [1, 5, 50, 14], "style": ["foreground": "#999999FF"], "measurement": ["truncated": true], "visible": true],
            ["kind": "text", "depth": 1, "frame": [7, 8, 50, 18], "visible": true, "tappable": true, "clippedBy": ["mask"]]
        ]
        let index = LoomElementIndex(rows)
        let area = CGRect(x: 5, y: 0, width: 90, height: 80)
        let issues = index.validate(safeArea: area)
        XCTAssertEqual(Set(issues.compactMap { $0["rule"] as? String }), ["spacing", "overlap", "alignment", "contrast", "target", "truncation", "clipping", "overflow"])
        XCTAssertFalse(index.validate(safeArea: area, dark: true).contains { $0["rule"] as? String == "contrast" })
        XCTAssertEqual(try index.query("overlaps")["count"] as? Int, 2)
    }

    private let rows: [[String: Any]] = [
        ["kind": "vstack", "id": "page", "depth": 0, "frame": [0, 0, 200, 100], "visible": true],
        ["kind": "text", "id": "title", "depth": 1, "frame": [10, 10, 80, 20], "text": "Clip me", "visible": true,
         "style": ["foreground": "#2481CC"], "measurement": ["truncated": true], "components": ["Header@12"]],
        ["kind": "button", "path": "0.1", "depth": 1, "frame": [70, 20, 60, 24], "text": "Send", "visible": true, "disabled": true, "clippedBy": ["mask"]],
        ["kind": "text", "id": "label", "depth": 2, "frame": [75, 24, 40, 16], "text": "Send", "visible": true]
    ]

    private func matches(_ selector: String) throws -> [String] {
        let found = try LoomElementIndex(rows).query(selector)["matches"] as? [[String: Any]] ?? []
        return found.map { $0["id"] as? String ?? $0["path"] as? String ?? "" }
    }

    func testSelectorsReadGeometryAncestryStyleAndState() throws {
        let expected: [(String, [String])] = [
            ("kind=text", ["title", "label"]),
            ("kind=text and truncated", ["title"]),
            ("ancestor=page and width<=60", ["0.1", "label"]),
            ("parent=button", ["label"]),
            ("component=Header", ["title"]),
            ("overlaps=title", ["0.1"]),
            ("color=#2481ccff", ["title"]),
            ("text~SEND", ["0.1", "label"]),
            ("state.disabled", ["0.1"]),
            ("clipped and kind!=text", ["0.1"]),
            ("y >= 20 and x < 75", ["0.1"]),
            ("role=heading", [])
        ]
        for (selector, ids) in expected { XCTAssertEqual(try matches(selector), ids, selector) }
    }

    func testInvalidSelectorsThrow() {
        let index = LoomElementIndex(rows)
        for selector in ["unknown", "width=wide", "width~10", "kind<text", "id=a=b", Array(repeating: "visible", count: 17).joined(separator: " and ")] {
            XCTAssertThrowsError(try index.query(selector), selector)
        }
    }

    func testAQueryCountsWhatDoesNotFitItsBudget() throws {
        let long = (0..<400).map { ["kind": "text", "depth": 0, "frame": [0, $0, 10, 10], "text": "Row \($0)", "visible": true] as [String: Any] }
        let answer = try LoomElementIndex(long).query("kind=text", tokens: 256)
        XCTAssertEqual(answer["count"] as? Int, 400)
        XCTAssertEqual(answer["more"] as? Bool, true)
        let shown = try XCTUnwrap(answer["matches"] as? [[String: Any]])
        XCTAssertFalse(shown.isEmpty)
        XCTAssertLessThanOrEqual(try JSONSerialization.data(withJSONObject: shown).count, 256 * 3)
    }

    func testContrastCompositesTranslucentLayers() {
        let index = LoomElementIndex([
            ["kind": "vstack", "depth": 0, "frame": [0, 0, 100, 40], "style": ["background": "#000000"], "visible": true],
            ["kind": "text", "depth": 1, "frame": [0, 0, 50, 20], "style": ["foreground": "#FFFFFF", "background": "#FFFFFF80"], "visible": true]
        ])
        XCTAssertEqual(LoomElementIndex.composite([255, 255, 255, 128], [0, 0, 0, 255]), [128, 128, 128, 255])
        XCTAssertEqual(try XCTUnwrap(index.contrast(1, canvas: [255, 255, 255, 255])), 3.95, accuracy: 0.01)
        XCTAssertNil(index.contrast(0, canvas: [255, 255, 255, 255]))
    }
}
