import Foundation
@testable import Loom3D
import XCTest

final class SharpMaterialTests: XCTestCase {
    func testAtRestTheCheapestGetSharpFirstAndNoneGetsCoarser() {
        let work = RasterMaterials3D.work, still = RasterMaterials3D.stillWork, nodes = (0..<3).map { _ in NSObject() }
        func detail(_ works: [Double], _ now: [RasterDetail3D]) -> [RasterDetail3D]? {
            let made = zip(nodes, zip(works, now)).map { node, one in
                RasterMaterial3D(node: ObjectIdentifier(node), slot: 0, arguments: [], model: (.zero, .zero, .zero), eye: .zero, localEye: .zero, light: .zero, viewport: .zero,
                                 time: 0, scale: 1, cost: 1, plain: RasterSurface3D(material: 1, roughness: 0, metalness: 0),
                                 blocks: SIMD8((0..<8).map { one.0 / Double(1 << (2 * $0)) }), detail: one.1)
            }
            return RasterMaterials3D.sharpened(made)
        }
        func blocks(_ steps: Int...) -> [RasterDetail3D] { steps.map { RasterDetail3D(step: $0) } }
        let plain = RasterDetail3D(step: 1, isPlain: true)
        XCTAssertNil(detail([work / 2, work / 2], blocks(1, 1)))
        XCTAssertEqual(detail([work * 3, work], blocks(4, 2)), blocks(1, 1))
        XCTAssertEqual(detail([still * 0.99, still * 1.5], blocks(16, 16)), blocks(1, 16))
        XCTAssertEqual(detail([still * 3], blocks(16)), blocks(2))
        XCTAssertEqual(detail([work * 9, .infinity, .nan], [plain, plain, plain]), [RasterDetail3D(), plain, plain])
        XCTAssertNil(detail([still * 300], blocks(16)))
    }
}
