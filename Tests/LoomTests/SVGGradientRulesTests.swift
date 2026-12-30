import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class SVGGradientRulesTests: XCTestCase {
    private func gradient(_ definitions: String, limits: VectorLimits = .app) throws -> (gradient: VectorGradient, content: VectorContent) {
        let (vector, warnings) = try LoomSVG.compile("<svg viewBox='0 0 100 50'>\(definitions)<rect width='9' height='9' fill='url(#g)'/></svg>", limits: limits)
        XCTAssertEqual(warnings, [])
        return (try XCTUnwrap(vector.content.gradients.first), vector.content)
    }

    func testLinearRGBAddsStopsAlongTheCurve() throws {
        func color(_ g: VectorGradient, at offset: Float) -> [Float] {
            let next = g.offsets.firstIndex { $0 >= offset } ?? 0, previous = max(0, next - 1)
            let span = g.offsets[next] - g.offsets[previous], t = span > 0 ? (offset - g.offsets[previous]) / span : 0
            return [24, 16, 8, 0].map { (shift: UInt32) in
                Float(g.colors[previous] >> shift & 0xff) * (1 - t) + Float(g.colors[next] >> shift & 0xff) * t
            }
        }
        let wide = "<stop stop-color='red' stop-opacity='.5'/><stop offset='1' stop-color='lime'/>"
        let (g, c) = try gradient("<defs color-interpolation='linearRGB'><linearGradient id='g'>\(wide)</linearGradient></defs>")
        XCTAssertNoThrow(try LoomVector.decode(LoomVector(c).encoded()))
        XCTAssertEqual(g.offsets, g.offsets.sorted())
        for step in 0...100 {
            let t = Double(step) / 100
            func curve(_ v: Double) -> Float {
                let power: Double = 1.055 * pow(v, 1 / 2.4)
                let encoded: Double = v <= 0.0031308 ? v * 12.92 : power - 0.055
                return Float(encoded * 255)
            }
            for (drawn, exact) in zip(color(g, at: Float(t)), [curve(1 - t), curve(t), 0, Float(128 + 127 * t)]) {
                XCTAssertEqual(drawn, exact, accuracy: 4, "\(step)")
            }
        }
        XCTAssertEqual(try gradient("<linearGradient id='g' color-interpolation='linearRGB'>\(wide)</linearGradient>", limits: .skinIcon).gradient.offsets.count, 16)
        XCTAssertEqual(try gradient("<g color-interpolation='linearRGB'><linearGradient id='g' color-interpolation='sRGB'>\(wide)</linearGradient></g>").gradient.offsets.count, 2)
        XCTAssertEqual(try gradient("<linearGradient id='g' color-interpolation='linearRGB'><stop stop-color='red'/><stop offset='.5' stop-color='red'/><stop offset='.5' stop-color='lime'/><stop offset='1' stop-color='lime'/></linearGradient>").gradient.offsets.count, 4)
    }
}
