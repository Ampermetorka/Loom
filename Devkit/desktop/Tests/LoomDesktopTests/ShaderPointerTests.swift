import Foundation
import LoomCompiler
@testable import LoomCore
@testable import LoomDesktop
@testable import LoomRenderer
import XCTest

final class ShaderPointerTests: XCTestCase {
    private static let shaders = """
    shader light \"\"\"
    LOOM_FILL(light) { return half4(half(0.5 + 0.5 * u.args[1].x), half(0.5 + 0.5 * u.args[1].y), half(u.args[1].z), 1.0h); }
    \"\"\"
    shader spark \"\"\"
    LOOM_INSTANCE(spark) { return half4(half(0.5 + 0.5 * u.args[1].x), half(0.5 + 0.5 * u.args[1].y), half(u.args[1].z), 1.0h); }
    \"\"\"
    """

    private func shot(_ view: String, _ steps: [String] = []) throws -> Data {
        let source = "\(Self.shaders)\nZStack { \(view) }.fillWidth().fillHeight().id(\"card\")"
        return try pictureData(source, CGSize(width: 100, height: 100), steps, trust: .app)
    }

    private func checkLight(_ view: (String) -> String, line: UInt = #line) throws {
        let waits = Array(repeating: ["--wait", "0.1"], count: 30).flatMap { $0 }, pointer = ".pointerTransform(reference: \"card\", shaderArgument: 1)"
        let rest = try shot(view("[0, 0, 0, 0]")), lit = try shot(view("[0.5, -0.5, 1, 0]"))
        XCTAssertNotEqual(rest, lit, line: line)
        XCTAssertEqual(try shot(view("[9, 9, 9, 9]") + pointer), rest, line: line)
        XCTAssertEqual(try shot(view("[9, 9, 9, 9]") + pointer, ["--hover", "75,25"] + waits), lit, line: line)
        XCTAssertEqual(try shot(view("[9, 9, 9, 9]") + pointer, ["--hover", "75,25"] + waits + ["--hover", "150,50"] + waits), rest, line: line)
    }

    func testInstancesFollowThePointer() throws {
        try checkLight { "MetalView(\"spark\", args: [0, \($0)], instances: [[\"x\": 20, \"y\": 20, \"width\": 30, \"height\": 30]]).frame(width: 40, height: 40)" }
    }
}
