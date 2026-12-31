@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class VectorPictureTests: XCTestCase {
    private let shades = "<defs><radialGradient id='round'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs>"

    private func shot(_ body: String) throws -> Data {
        let svg = "<svg viewBox='0 0 100 100' preserveAspectRatio='none'>\(shades)\(body)</svg>"
        let source = "ZStack { Svg(\"\"\"\(svg)\"\"\").frame(width: 100, height: 100) }.frame(width: 200, height: 100)"
        return try pictureData(source, CGSize(width: 200, height: 100))
    }

    func testACompoundCutoutKeepsItsCoverageInAPicture() throws {
        let swatch = "<circle cx='5' cy='5' r='3' fill='url(#round)'/>"
        for (rule, hole) in [("evenodd", "M32 32 H68 V68 H32 Z"), ("nonzero", "M32 32 V68 H68 V32 Z")] {
            let ring = "M10.25 10.25 H89.75 V89.75 H10.25 Z \(hole)"
            let clip = "<defs><clipPath id='ring'><path d='\(ring)' clip-rule='\(rule)'/></clipPath></defs>"
            let cutout = "<rect x='10.25' y='10.25' width='79.5' height='79.5' fill='red' clip-path='url(#ring)'/>"
            let silhouette = "<path d='\(ring)' fill-rule='\(rule)' fill='red'/>"
            let partial = "<rect x='50' y='10.25' width='39.75' height='79.5' fill='red' clip-path='url(#ring)'/>"
            let expected = try shot(silhouette + swatch)
            XCTAssertEqual(try shot(clip + cutout + swatch), expected, rule)
            XCTAssertNotEqual(try shot(clip + partial + swatch), expected, rule)
            XCTAssertNotEqual(try shot(clip + partial + swatch), try shot(swatch), rule)
        }
    }
}
