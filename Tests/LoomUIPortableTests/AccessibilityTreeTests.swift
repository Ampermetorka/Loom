import Foundation
@testable import LoomCore
@testable import LoomUI
import XCTest

final class AccessibilityTreeTests: XCTestCase {
    func testASecretTextIsHeardWholeAndIsNeverHandedToRust() throws {
        let slots = ["padded", "blank", "second", "chevron", "arrow", "marked"]
        let rows = [("blankRow", "blank"), ("row", "padded"), ("chevronRow", "chevron"), ("arrowRow", "arrow"), ("markedRow", "marked")]
        let host = try AccessibilityHostStub("""
        VStack {
            \(slots.map { "Text(\"\").secretText(\"\($0)\").id(\"\($0)\")" }.joined(separator: "; "))
            \(rows.map { "HStack { Text(\"Phrase\"); Text(\"\").secretText(\"\($0.1)\") }.onTap { }.id(\"\($0.0)\")" }.joined(separator: "; "))
            HStack { Text("").secretText("padded"); Text("").secretText("second") }.onTap { }.id("two")
        }
        """)
        let marked = "\u{03B6}\u{E000}0.0\u{E001}\u{03C9}"
        host.secrets = ["padded": " \n\u{00A0}ζωρ\u{200B} ", "blank": " \n ", "second": "ψιτ", "chevron": " ψιτ › ", "arrow": "›", "marked": marked]
        host.readsSensitive = true
        var calls: Set<String> = []
        LoomAccessibilityRole.crossing = { call, text in
            calls.insert("\(call)")
            XCTAssertFalse(text.unicodeScalars.contains { (0x370...0x3FF).contains($0.value) }, "a secret crossed in \(call)")
        }
        addTeardownBlock { LoomAccessibilityRole.crossing = nil }
        func heard(_ id: String) throws -> [String] {
            let info = host.accessibilityInfo(for: try host.element(id), prefix: "")
            guard case let .text(value) = info.value else { return [info.label, ""] }
            return [info.label, value]
        }
        let expected = ["padded": ["ζωρ", "ζωρ"], "blank": ["", ""], "chevron": ["ψιτ ›", "ψιτ ›"], "marked": [marked, marked],
                        "blankRow": ["Phrase", ""], "row": ["Phrase", "ζωρ"], "chevronRow": ["Phrase", "ψιτ ›"], "arrowRow": ["Phrase", "›"],
                        "markedRow": ["Phrase", marked], "two": ["ζωρ", "ψιτ"]]
        for (id, words) in expected { XCTAssertEqual(try heard(id), words, id) }
        XCTAssertEqual(calls, ["loom_access_trim", "loom_access_chevron"])
        host.readsSensitive = false
        for id in expected.keys { XCTAssertFalse(try heard(id).joined().unicodeScalars.contains { (0x370...0x3FF).contains($0.value) }, id) }
    }

    private func moves(_ view: String, everywhere: Bool, isAttached: () -> Bool = { true }) throws -> [String: [CGFloat]] {
        let host = try AccessibilityHostStub("VStack { \(view) }"), row = try host.element("row")
        var moves: [String: [CGFloat]] = [:]
        LoomAccessibilityReveal.scroll(to: row, everywhere: everywhere, isAttached: isAttached) { scroll, distance in
            moves[scroll.style.id, default: []].append(distance)
            if scroll.kind == .hscroll { scroll.scrollOffset.x += distance } else { scroll.scrollOffset.y += distance }
        }
        return moves
    }

    private func row(above: Int, height: Int = 20, left: Int = 0, width: Int = 20) -> String {
        """
        ScrollView {
            VStack(spacing: 0, alignment: .leading) {
                Rect().frame(width: 10, height: 300)
                ScrollView {
                    VStack(spacing: 0, alignment: .leading) {
                        Rect().frame(width: 10, height: \(above))
                        ScrollView(.horizontal) {
                            HStack(spacing: 0) {
                                Rect().frame(width: \(left), height: 10)
                                Rect().frame(width: \(width), height: \(height)).id("row")
                                Rect().frame(width: 500, height: 10)
                            }
                        }.frame(width: 100, height: \(height)).id("strip")
                        Rect().frame(width: 10, height: 500)
                    }
                }.frame(width: 100, height: 100).id("list")
                Rect().frame(width: 10, height: 500)
            }
        }.frame(width: 100, height: 200).id("page")
        """
    }

    func testRevealStopsAtTheNearestList() throws {
        XCTAssertEqual(try moves(row(above: 90, left: 90), everywhere: false), ["strip": [10], "list": [10]])
        XCTAssertEqual(try moves(row(above: 90, left: 90), everywhere: true), ["strip": [10], "list": [10], "page": [200]])
        XCTAssertEqual(try moves(row(above: 40, left: 40), everywhere: false), [:])
        XCTAssertEqual(try moves(row(above: 40, left: 40), everywhere: true), ["page": [160]])
    }

    func testAViewLargerThanTheListShowsItsStart() throws {
        XCTAssertEqual(try moves(row(above: 30, height: 150, left: 40, width: 250), everywhere: false), ["strip": [40], "list": [30]])
        XCTAssertEqual(try moves(row(above: 0, height: 150), everywhere: false), ["list": [0]])
    }

    func testRevealEndsWhenTheRowIsGone() throws {
        var checks = 0
        XCTAssertEqual(try moves(row(above: 90, left: 90), everywhere: true) { checks += 1; return checks < 4 }, ["strip": [10]])
        XCTAssertEqual(try moves(row(above: 90, left: 90), everywhere: false) { false }, ["strip": [10], "list": [10]])
    }
}
