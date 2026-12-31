import XCTest
import LoomCompiler
@testable import LoomCore

final class RuleWordingTests: XCTestCase {
    private final class Wording: LoomEnvironment {
        func localized(_ key: String) -> String { key == "item_other" ? "%d items" : "View Votes ()" }
        func formatted(_ key: String, _ args: [Value]) -> String? { args.first?.asInt.flatMap { $0 == 87 ? "\(key) \($0)" : nil } }
    }

    func testARuleGetsTheTextThatTheHostWordsFromTheArguments() throws {
        let document = try LoomCompiler.compile("""
        state output = nil
        on one(n) { output = l10n("votes", n ?? 0) }
        on many(n) { output = l10nPlural("item", n) }
        Spacer()
        """)
        let rules = LoomRules(document: document, environment: Wording(), trust: .app)
        XCTAssertEqual(rules.run("one", [.int(87)], reading: "output"), .string("votes 87"))
        XCTAssertEqual(rules.run("many", [.int(87)], reading: "output"), .string("item_other 87"))
        XCTAssertEqual(rules.run("many", [.int(3)], reading: "output"), .string("3 items"))
    }
}
