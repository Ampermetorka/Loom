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
