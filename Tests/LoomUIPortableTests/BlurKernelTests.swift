import LoomCore
import XCTest
@testable import LoomUI

final class BlurKernelTests: XCTestCase {
    func testOrdinaryBlurKeepsThePairedOffsetsAndNormalizedWeights() throws {
        func weights(_ sigma: Float) throws -> [Float] {
            let pass = LoomShaderPass(name: nil, radius: sigma, args: [], scale: 1)
            let draws = LoomShaderChainPlan.draws([pass], width: 2, height: 2, size: CGSize(width: 2, height: 2), scale: 1)
            let uniform = try XCTUnwrap(draws.first?.blur)
            return Array(uniform.dropFirst(4).prefix(Int(uniform[2]) * 2))
        }

        let taps = try weights(1)
        let expected: [Float] = [0, 0.39905028, 1.1824255, 0.29604182, 3, 0.004433048]
        XCTAssertEqual(taps.count, expected.count)
        for (actual, expected) in zip(taps, expected) {
            XCTAssertEqual(actual, expected, accuracy: 1e-6)
        }

        let wide = try weights(100)
        XCTAssertEqual(wide.count, 128)
        XCTAssertTrue(wide.allSatisfy(\.isFinite))
        let total = stride(from: 3, to: wide.count, by: 2).reduce(wide[1]) { $0 + 2 * wide[$1] }
        XCTAssertEqual(total, 1, accuracy: 1e-6)
    }
}
