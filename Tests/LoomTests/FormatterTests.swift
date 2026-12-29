import XCTest
import LoomCompiler
import LoomCore

final class FormatterTests: XCTestCase {
    func testFormattingPreservesOrdinaryMultilineStringValues() throws {
        let source = #"""
        VStack {
         Text("Control"); Text("Plain
          Café 👩🏽‍💻


         same indent")
         Text("Count: \(1 + 2)
           same café")
        }
        """#
        let expected = #"""
        VStack {
            Text("Control"); Text("Plain
          Café 👩🏽‍💻


         same indent")
            Text("Count: \(1 + 2)
           same café")
        }
        """#

        for lineEnding in ["\n", "\r\n"] {
            let original = source.replacingOccurrences(of: "Plain\n", with: "Plain   \n").replacingOccurrences(of: "\n", with: lineEnding)
            let formatted = LoomFormatter.format(original)
            let originalDocument = try LoomCompiler.compile(original)
            let formattedDocument = try LoomCompiler.compile(formatted)
            let before = LoomTestPage(document: originalDocument).root.children.map(\.style.text)
            let after = LoomTestPage(document: formattedDocument).root.children.map(\.style.text)
            XCTAssertEqual(before, [
                "Control",
                ["Plain   ", "  Café 👩🏽‍💻", "", "", " same indent"].joined(separator: lineEnding),
                ["Count: 3", "   same café"].joined(separator: lineEnding),
            ])
            XCTAssertEqual(after, before)
            XCTAssertTrue(formattedDocument.encoded() == originalDocument.encoded())
            let expectedSource = expected.replacingOccurrences(of: "Plain\n", with: "Plain   \n").replacingOccurrences(of: "\n", with: lineEnding)
            XCTAssertEqual(formatted, expectedSource)
            XCTAssertEqual(LoomFormatter.format(formatted), formatted)
        }
    }

    func testIndentationAfterLexerRecoveryIgnoresQuotedAndCommentedBrackets() {
        let lines = ["VStack {", "Text(\"Café 👋\") `", "HStack {", "Text(\"]}\") // {", "}", ".padding(4)", "}"]
        let expected = ["VStack {", "  Text(\"Café 👋\") `", "  HStack {", "    Text(\"]}\") // {", "  }", "    .padding(4)", "}"]
        for ending in ["\n", "\r\n"] {
            let formatted = LoomFormatter.format(lines.joined(separator: ending), indent: "  ")
            XCTAssertTrue(formatted.utf8.elementsEqual(expected.joined(separator: ending).utf8))
        }
    }
}
