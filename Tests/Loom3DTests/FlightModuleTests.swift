import XCTest
import AppKit
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore
import LoomTools

final class FlightGalleryTests: XCTestCase {
    func testThePartsOfTheBirdFollowItsBody() throws {
        Loom3D.install()
        Loom3D.headless = true
        defer { Loom3D.headless = false }
        let page = try XCTUnwrap(GalleryFixtures.page("g3d-flight"))
        let v = try loomView(page.source, width: 800, height: 600, trust: .user)
        v.startSources()
        v.updateNow()
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        v.runtime.set("target", .list([.int(18), .double(6.1), .int(-26)]))
        for _ in 0..<(40 * 60) where v.runtime.value(of: "delivered") != .int(1) { p.tick(1 / 60) }
        let wing = try XCTUnwrap(p.scene.nodes.first { $0.attachTargetId == "bird" })
        XCTAssertLessThan(simd_distance(F3(wing.world.columns.3.x, wing.world.columns.3.y, wing.world.columns.3.z), p.scene.node("bird")!.bodyPos), 1, "attached parts follow the body")
    }
}
