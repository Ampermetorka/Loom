import Foundation
@testable import LoomCore
@testable import LoomUI
import XCTest

final class AccessibilityTreeTests: XCTestCase {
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
