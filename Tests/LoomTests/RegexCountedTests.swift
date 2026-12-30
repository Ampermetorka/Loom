import Foundation
import XCTest
@testable import LoomCore

final class RegexCountedTests: XCTestCase {
    func testSmallLanguagesAgainstFoundationAndExpandedForms() throws {
        let cases = [("a{0,3}b", "a?a?a?b"), ("(a|b){2,4}a", "(a|b)(a|b)(a|b)?(a|b)?a"),
                     ("(ab){1,}", "(ab)+"), ("a{2,}b{0,2}", "aa+b?b?"),
                     ("(a?b){2}", "(a?b)(a?b)"), ("(aa|a){1,3}b", "(aa|a)(aa|a)?(aa|a)?b")]
        let inputs = (1..<128).map { bits in String(String(bits, radix: 2).dropFirst().map { $0 == "1" ? Character("a") : Character("b") }) }
        let runtime = try loomRuntime("""
        state out = nil
        on run(inputs, pattern, expanded) {
            out = map(inputs, s => [regexExtract(s, pattern), regexMatches(s, pattern), regexFindAll(s, pattern) == regexFindAll(s, expanded)])
        }
        Text("")
        """, trust: .app)
        for (pattern, expanded) in cases {
            let reference = try NSRegularExpression(pattern: pattern)
            runtime.handle("run", [.list(inputs.map { .string($0) }), .string(pattern), .string(expanded)])
            let answers = try XCTUnwrap(runtime.value(of: "out")?.asList)
            XCTAssertEqual(answers.count, inputs.count)
            for (input, answer) in zip(inputs, answers) {
                let match = reference.firstMatch(in: input, range: NSRange(input.startIndex..., in: input))
                let expected = match.map { Value.string((input as NSString).substring(with: $0.range)) }
                XCTAssertEqual(answer, .list([expected ?? .null, .bool(expected != nil), .bool(true)]), "\(pattern) on \(input)")
            }
        }
    }
}
