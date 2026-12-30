import Foundation
import XCTest
@testable import LoomCore

final class RegexBoundaryTests: XCTestCase {
    func testASCIIAgainstFoundation() throws {
        let patterns = [#"\b\w+\b"#, #"\B\w"#, #"\b[a_]{1,3}\B"#, #"\B!\B"#, #"a\b|\B_"#, #"^\b.*\b$"#]
        let alphabet = ["a", "_", "!", "2"]
        let inputs = (1...1365).map { code in
            var value = code
            var input = ""
            while value > 1 {
                input += alphabet[(value - 2) % 4]
                value = (value - 2) / 4 + 1
            }
            return input
        }
        let runtime = try loomRuntime("""
        state found = nil
        state matched = nil
        on run(inputs, pattern) {
            found = map(inputs, s => regexFindAll(s, pattern))
            matched = map(inputs, s => regexMatches(s, pattern))
        }
        Text("")
        """, trust: .app)
        for pattern in patterns {
            let reference = try NSRegularExpression(pattern: pattern)
            runtime.handle("run", [.list(inputs.map { .string($0) }), .string(pattern)])
            let found = try XCTUnwrap(runtime.value(of: "found")?.asList), matched = try XCTUnwrap(runtime.value(of: "matched")?.asList)
            XCTAssertEqual([found.count, matched.count], [inputs.count, inputs.count])
            for (index, input) in inputs.enumerated() {
                let expected = reference.matches(in: input, range: NSRange(input.startIndex..., in: input)).map {
                    (input as NSString).substring(with: $0.range)
                }
                XCTAssertEqual(found[index], .list(expected.map { .string($0) }), "\(pattern) on \(input)")
                XCTAssertEqual(matched[index], .bool(!expected.isEmpty), "\(pattern) on \(input)")
            }
        }
    }
}
