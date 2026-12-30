@testable import LoomCore
import XCTest

final class RowSwipeTests: XCTestCase {
    private func fields(_ id: String, _ extra: [String: Value] = [:]) -> Value {
        .record(LoomRecord(extra.merging(["id": .string(id)]) { $1 }))
    }

    private func lists(leading: [Value] = [], trailing: [Value] = []) -> LoomSwipeOptionLists {
        LoomSwipeOptionLists(LoomRecord(["leading": .list(leading), "trailing": .list(trailing)]))
    }

    private func element(id: String = "row", disabled: Bool = false, onReveal: Int32? = 7, reveal: Value? = nil) -> Element {
        let element = Element(node: 0, kind: .rect)
        let baseReveal: Value = .record(LoomRecord(["trailing": .list([fields("pin")])]))
        element.updateStyle {
            $0.id = id
            $0.disabled = disabled
            $0.onReveal = onReveal
            $0.reveal = reveal ?? baseReveal
        }
        return element
    }

    func testRowFieldsNeedAnEnabledRowWithARevealAction() {
        let reveal = Value.record(LoomRecord(["trailing": .list([fields("pin")])]))
        XCTAssertEqual(element(reveal: reveal).swipeFields?["trailing"], .list([fields("pin")]))
        XCTAssertNotNil(element(reveal: .record(LoomRecord())).swipeFields)
        XCTAssertNil(element(disabled: true, reveal: reveal).swipeFields)
        XCTAssertNil(element(onReveal: nil, reveal: reveal).swipeFields)
        XCTAssertNil(element(reveal: .string("pin")).swipeFields)
        XCTAssertNil(element(reveal: .null).swipeFields)
    }

    func testRawListChangesCanKeepTheSameOptions() {
        let pin = fields("pin"), archive = fields("archive")
        let initial = lists(leading: [pin], trailing: [archive])
        let sameParsed = lists(leading: [pin], trailing: [.string("ignored")])
        XCTAssertNotEqual(initial, sameParsed)
        XCTAssertEqual(initial.options(direction: 1, rightToLeft: false), sameParsed.options(direction: 1, rightToLeft: false))
        let regrouped = lists(leading: [fields("unpin", ["animationGroup": .string("pin")])], trailing: [archive])
        let equal = lists(leading: [fields("unpin", ["animationGroup": .string("pin")]), .string("ignored")], trailing: [archive])
        XCTAssertNotEqual(regrouped, equal)
        XCTAssertEqual(regrouped.options(direction: 1, rightToLeft: false), equal.options(direction: 1, rightToLeft: false))
    }
}
