import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class RegexCategoryTests: XCTestCase {
    func testEveryScalarOfTheBasicPlaneFallsInItsGeneralCategory() throws {
        let runtime = try loomRuntime(#"""
        state out = nil
        on run(parts) { out = map(["\\p{L}", "\\p{M}", "\\p{N}"], name => map(parts, s => regexFindAll(s, name, 64))) }
        Text("")
        """#, trust: .app)
        var counts = [0, 0, 0]
        for start in stride(from: 0 as UInt32, to: 0x20000, by: 4096) {
            let parts = stride(from: start, to: start + 4096, by: 64).map { from in (from ..< from + 64).compactMap(Unicode.Scalar.init) }
            runtime.handle("run", [.list(parts.map { part in .string(String(String.UnicodeScalarView(part))) })])
            let classes = try XCTUnwrap(runtime.value(of: "out")?.asList)
            XCTAssertEqual(classes.count, 3)
            for (i, answers) in classes.enumerated() {
                let answers = answers.asList ?? []
                XCTAssertEqual(answers.count, parts.count)
                for (part, answer) in zip(parts, answers) {
                    let expected = part.filter { scalar in
                        switch scalar.properties.generalCategory {
                        case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter: return i == 0
                        case .nonspacingMark, .spacingMark, .enclosingMark: return i == 1
                        case .decimalNumber, .letterNumber, .otherNumber: return i == 2
                        default: return false
                        }
                    }
                    let found = (answer.asList ?? []).flatMap(\.text.unicodeScalars).filter { $0.properties.generalCategory != .unassigned }
                    XCTAssertEqual(found, expected, "class \(i)")
                    counts[i] += found.count
                }
            }
        }
        XCTAssertTrue(counts.allSatisfy { $0 > 500 }, "\(counts)")
    }

    func testTrimmingEqualsTrimmingCharactersInTheInvertedAlphanumerics() throws {
        let runtime = try loomRuntime(#"""
        state out = nil
        on run(arg) { out = map(arg, s => regexExtract(s, "[\\p{L}\\p{M}\\p{N}]((.|\\n|\\r)*[\\p{L}\\p{M}\\p{N}])?") ?? "") }
        Text("")
        """#, trust: .app)
        let cores = ["hello", "two words", "Привет, мир", "Ёжик №5", "مرحبا بك", "مُحَمَّد", "e\u{301}", "a\u{323}\u{301}b", "٣ كتب", "x", "王小明", "𐐀", "line\nbreak"]
        let edges = ["", " ", "--", "!?", "\n\t", "🙂", "«", "»…", "_", "\u{200D}", "\u{301}"]
        let inputs = cores.flatMap { core in edges.flatMap { a in edges.map { a + core + $0 } } } + edges
        #if os(Linux) || os(Windows)
        let expected = inputs.map { input -> Value in
            let scalars = input.unicodeScalars
            let keep = CharacterSet.alphanumerics.contains
            guard let start = scalars.firstIndex(where: keep), let end = scalars.lastIndex(where: keep) else { return .string("") }
            return .string(String(scalars[start...end]))
        }
        #else
        let expected = inputs.map { Value.string($0.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)) }
        #endif
        _ = runtime.handle("run", [.list(inputs.map { .string($0) })])
        let actual = runtime.value(of: "out")?.asList ?? []
        XCTAssertEqual(actual.count, expected.count)
        for (i, value) in actual.enumerated() where value != expected[i] { XCTFail("\(inputs[i].debugDescription): \(value) is not \(expected[i])") }
    }
}
