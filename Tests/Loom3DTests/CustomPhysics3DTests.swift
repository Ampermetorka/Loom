import XCTest
import AppKit
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class CustomPhysics3DTests: Headless3DTestCase {
    func make(_ source: String, trust: LoomTrust = .user) throws -> (LoomView, LoomScenePlugin) { try loadScene(source, trust: trust) }

    func num(_ v: LoomView, _ name: String) -> Double { v.runtime.value(of: name)?.asDouble ?? .nan }

    static let custom = """
    import g3d
    state info = ["mass": 0]
    state touching = 0
    state near = []
    state lift = true
    on fixedTick(dt) {
        let b = g3d.body("pod")
        if lift { g3d.force("pod", [0, 9.81 * b.mass, 0]) }
        info = b
        touching = count(g3d.contacts("box"))
        near = g3d.overlap([4, 0.8, 0], 0.1)
    }
    Scene3D(tickHz: 60) {
        Mesh(.plane).size([40, 1, 40]).body3d(.static).id("floor")
        Mesh(.sphere).size(0.5).position([0, 3, 0]).body3d(.custom, mass: 2).id("pod")
        Mesh(.box).size(1).position([4, 0.5, 0]).body3d(.custom, mass: 5, inertia: [1, 1, 1]).id("box")
    }.frame(height: 300)
    """

    func testCustomBodyForcesQueriesAndContacts() throws {
        let (v, p) = try make(CustomPhysics3DTests.custom)
        for _ in 0..<120 { p.tick(1 / 60) }
        let info = try XCTUnwrap(v.runtime.value(of: "info")?.asRecord)
        XCTAssertEqual(info["mass"]?.asDouble ?? 0, 2, accuracy: 1e-4)
        XCTAssertEqual(try XCTUnwrap(p.scene.node("pod")).bodyPos.y, 3, accuracy: 0.02, "a force equal to its weight holds it up")
        XCTAssertEqual(num(v, "touching"), 1)
        XCTAssertEqual(v.runtime.value(of: "near"), .list([.string("box")]))
        p.perform("g3d.setSpin", [.string("box"), .list([.int(0), .int(2), .int(0)])])
        XCTAssertEqual(p.query("g3d.body", [.string("box")]).asRecord?["spin"]?.asList?[1].asDouble ?? 0, 2, accuracy: 1e-4)
        p.perform("g3d.orient", [.string("pod"), .list([.int(0), .double(0.7071068), .int(0), .double(0.7071068)])])
        let fwd = try XCTUnwrap(p.query("g3d.body", [.string("pod")]).asRecord?["forward"]?.asList)
        XCTAssertEqual(fwd[0].asDouble ?? 0, -1, accuracy: 1e-4)
        v.runtime.set("lift", .bool(false))
        for _ in 0..<120 { p.tick(1 / 60) }
        XCTAssertLessThan(try XCTUnwrap(p.scene.node("pod")).bodyPos.y, 1)
    }
}
