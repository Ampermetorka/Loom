import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SVGFilterTests: XCTestCase {
    private func compile(_ body: String, limits: VectorLimits = .app, warnings expected: [String] = []) throws -> VectorContent {
        let (vector, warnings) = try LoomSVG.compile("<svg viewBox='0 0 100 100'>\(body)</svg>", limits: limits)
        XCTAssertEqual(warnings, expected, body)
        XCTAssertEqual(try LoomVector.decode(vector.encoded(), limits: limits), vector)
        return vector.content
    }

    func testAnOlderReaderDrawsWithoutTheEffects() throws {
        let c = try compile("<path d='M0 0h9' stroke='red' stroke-dasharray='3 2'/><rect width='9' height='9' filter='drop-shadow(-3px 2px 1px #12345678)'/>")
        var old = c
        old.dashes += VectorEffect.pack(c.effects, c.nodes)
        old.effects = []
        for index in old.nodes.indices { old.nodes[index].effect = -1 }
        XCTAssertNoThrow(try LoomVector.decode(LoomVector(old).encoded()))
        XCTAssertEqual(LoomVector(old).encoded(), LoomVector(c).encoded())
        for broken in [old.dashes.count - 1, old.dashes.count - 3, old.dashes.count - 4, 2] {
            var damaged = old
            damaged.dashes[broken] = 77
            XCTAssertNoThrow(try LoomVector.decode(LoomVector(damaged).encoded()))
        }
        XCTAssertEqual(LoomVector(try compile("<rect width='9' height='9'/>")).encoded().count, 92)
    }
}
