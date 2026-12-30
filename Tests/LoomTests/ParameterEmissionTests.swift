import XCTest
import LoomCore
@testable import LoomCompiler

final class ParameterEmissionTests: XCTestCase {
    private static let header = """
    state count = 3
    state name = "Ada"
    state flag = false
    state item = ["width": 12, "title": "One"]
    func twice(x) = x == nil ? 0 : [x, x]
    func pick(a, b) = flag ? a : (b ?? count)
    func wrap(x) = [x]

    """

    func testAStoredExpressionDoesNotKeepTheRoomOfALongerOne() throws {
        let long = "[" + (0..<60).map { "count + \($0)" }.joined(separator: ", ") + "]"
        let short = (0..<20).map { "Row(a: flag ? [\($0), name] : [count, \($0)])" }.joined(separator: "\n")
        let document = try LoomCompiler.compile(Self.header + "component Row(a) { Text(str(a)).opacity(a[0]) }\nVStack {\nText(str(\(long)))\n\(short)\n}")
        let code = document.exprs.map(\.code)
        XCTAssertGreaterThan(code.map(\.count).max() ?? 0, 180)
        XCTAssertGreaterThan(code.count, 40)
        for expression in code where expression.count < 20 { XCTAssertLessThan(expression.capacity, 40) }
    }
}
