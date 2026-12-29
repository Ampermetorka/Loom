import Foundation
@testable import LoomCore
import XCTest

final class MetalGlassNumbersTests: XCTestCase {
    func testEveryNameHasItsOwnNumber() {
        XCTAssertEqual(MetalGlassNumber.names.count, MetalGlassNumber.allCases.count)
        XCTAssertEqual(Set(MetalGlassNumber.names), Set(MetalGlassInputs.serverDefaults.keys).union(["KeyFillHighlightSpreadSDR"]))
        var inputs = MetalGlassInputs()
        for (k, name) in MetalGlassNumber.names.enumerated() { inputs.numbers[name] = Double(k) + 0.5 }
        for (number, name) in zip(MetalGlassNumber.allCases, MetalGlassNumber.names) {
            XCTAssertEqual("\(number)".lowercased(), name.lowercased())
            XCTAssertEqual(MetalGlassNumber(name: name), number)
            XCTAssertEqual(inputs.num(number), Double(number.rawValue) + 0.5, name)
            XCTAssertEqual(inputs.num(name), Double(number.rawValue) + 0.5, name)
        }
    }

    func testANumberThatIsNotSetReadsTheDefaultAndStaysUnset() {
        var inputs = MetalGlassInputs()
        for name in MetalGlassNumber.names {
            XCTAssertFalse(inputs.has(name))
            XCTAssertNil(inputs.numbers[name])
            XCTAssertEqual(inputs.num(name), MetalGlassInputs.serverDefaults[name] ?? 0, name)
        }
        inputs.numbers[.keyFillHighlightSpread] = 2
        XCTAssertEqual(inputs.num(.keyFillHighlightSpreadSDR), 2)
        XCTAssertFalse(inputs.has("KeyFillHighlightSpreadSDR"))
        var twin = inputs
        twin["BlurRadius"] = MetalGlassInputs.serverDefaults["BlurRadius"] ?? 0
        XCTAssertNotEqual(inputs, twin)
        twin.numbers["BlurRadius"] = nil
        XCTAssertEqual(inputs, twin)
        XCTAssertEqual(inputs.hashValue, twin.hashValue)
        XCTAssertEqual(inputs.num("NoSuchNumber"), 0)
    }

    func testUniformListsAreClampedPaddedAndWrittenInOrder() throws {
        let values: [Float] = [1, -0.0, .infinity, -.infinity, .nan, 2.5]
        let padded = GlassProgramBuilder.padded(values, 8)
        XCTAssertEqual(padded.map(\.bitPattern), [Float(1), -0.0, 1e30, -1e30, .nan, 2.5, 0, 0].map(\.bitPattern))
        XCTAssertEqual(GlassProgramBuilder.padded(values, 2).map(\.bitPattern), [Float(1), -0.0].map(\.bitPattern))
        let step = GlassProgramStep(shader: .body, entry: .glassFrag, target: .frame,
                                    action: .draw(blend: .replace, first: 0, count: 3, area: [0, 0, 1, 1]),
                                    bindings: [.uniform(padded), .storage(values)])
        let program = GlassProgram(bounds: [0, 0, 1, 1], textures: [], images: [], steps: [step])
        let encoded = try XCTUnwrap(program.encoded())
        let words: [UInt32] = [5, 8] + padded.map(\.bitPattern) + [6, 6] + values.map(\.bitPattern)
        let expected = words.flatMap { word in (0..<4).map { UInt8(truncatingIfNeeded: word >> ($0 * 8)) } }
        XCTAssertEqual(Array(encoded.suffix(expected.count)), expected)
    }
}

extension Float {
    var half: Float {
        let step = Float(sign: .plus, exponent: max(exponent, -14) - 10, significand: 1)
        let rounded = (magnitude / step).rounded(.toNearestOrEven) * step
        return (self < 0 ? -1 : 1) * (rounded > 65504 ? .infinity : rounded)
    }
}
