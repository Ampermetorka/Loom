@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
@testable import LoomCore
@_spi(LoomDesktop) import LoomUI
import XCTest

final class InstanceRecordTests: XCTestCase {
    private let shader = """
    shader halves \"\"\"
    LOOM_INSTANCE(halves) {
        return instance.uv.x < 0.5 && u.targetSize.x == u.size.x * u.scale ? half4(half3(instance.args.rgb), 1) * half(instance.opacity) : half4(0);
    }
    \"\"\"

    """

    private func shot(_ source: String, scale: Int = 1, trust: LoomTrust = .app, state: [String: Value] = [:]) throws -> Data {
        let screen = try Screen(document: LoomCompiler.compile(source, trust: trust), title: "", size: CGSize(width: 16, height: 16), state: state, trust: trust)
        let id = loom_image_create()
        defer { loom_image_close(id) }
        screen.images.host = { name, _ in
            guard name == "pair" else { return nil }
            let rgba: [UInt8] = [255, 0, 0, 255, 0, 0, 255, 255]
            XCTAssertTrue(loom_image_show(id, 2, 1, rgba, rgba.count))
            return HostPicture(id: id)
        }
        return try pictureData(screen, ["--scale", "\(scale)"])
    }

    func testGridCellsSampleTheirOwnRegion() throws {
        let source = """
        MetalView("atlas", instances: [
            ["x": 4, "y": 8, "width": 8, "height": 16, "cell": 1],
            ["x": 12, "y": 8, "width": 8, "height": 16]
        ], textures: [["asset": "pair", "grid": [2, 1], "filter": "nearest"]]).frame(width: 16, height: 16)
        """
        let reference = ##"""
        HStack(spacing: 0) {
            Rect().fill("#0000ff").frame(width: 8, height: 16)
            Rect().fill("#ff0000").frame(width: 8, height: 16)
        }
        """##
        let expected = try shot(reference)
        XCTAssertEqual(try shot(source), expected)
        let tiles = """
        shader tiles \"\"\"
        LOOM_INSTANCE(tiles) {
            if (instance.cellRect.z != 0.5 || instance.cell + instance.index != 1.0) { return half4(0); }
            return inputs.sample0(instance.cellUV) * half(instance.opacity);
        }
        \"\"\"

        """
        XCTAssertEqual(try shot(tiles + source.replacingOccurrences(of: "atlas", with: "tiles")), expected)
    }
}
