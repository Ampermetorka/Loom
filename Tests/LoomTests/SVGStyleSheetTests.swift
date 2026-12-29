import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SVGStyleSheetTests: XCTestCase {
    func testUnsupportedSelectorsGiveFewWarnings() throws {
        let selectors = (0..<200).map { "rect:x\($0)" }.joined(separator: ",")
        let source = "<svg viewBox='0 0 9 9'><style>\(selectors) { fill: red }</style><rect width='1' height='1'/></svg>"
        let warnings = try LoomSVG.compile(source, limits: .untrusted).warnings
        XCTAssertEqual(warnings.count, 32)
        XCTAssertEqual(warnings, (0..<32).map { "the style selector rect:x\($0) is not supported and is ignored" })
    }
}
