@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import LoomUI
import XCTest

final class SceneRuntime3DTests: XCTestCase {
    private func dropped(_ handlers: Set<String> = []) throws -> (core: SceneRuntime3D, physics: ScenePhysics, runtime: LoomTestPage) {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        Scene3D(shadows: false) {
            Mesh(.plane).size([10, 1, 10]).body3d(.static).id("floor")
            Mesh(.sphere).position([0, 1.5, 0]).body3d(.dynamic).id("ball")
        }
        """), trust: .app)
        let core = SceneRuntime3D()
        core.handlers = handlers
        _ = core.scene.sync(try XCTUnwrap(runtime.root))
        core.syncPhysics(trust: .app, fixedTicking: false) { _ in }
        return (core, try XCTUnwrap(core.physics), runtime)
    }

    func testAChangedBodyDoesNotRestartAWorldThatWasStopped() throws {
        let (core, physics, _) = try dropped()
        physics.world.watchdog.clock = { 1000 }
        for _ in 0..<120 { _ = physics.advance(1.0 / 60) }
        XCTAssertTrue(physics.world.watchdog.paused)
        core.scene.bodiesChanged = true
        core.syncPhysics(trust: .app, fixedTicking: false) { _ in }
        XCTAssertTrue(physics.world.watchdog.paused)
        core.applyConfig(.record(["gust": .double(2)]), trust: .app) { _ in }
        XCTAssertFalse(physics.world.watchdog.paused)
    }

    func testNewWindKeepsASceneWithoutBodiesAwake() {
        let core = SceneRuntime3D()
        core.applyConfig(.record(["gust": .double(1)]), trust: .app) { _ in }
        XCTAssertFalse(core.physicsAwake)
        core.applyConfig(.record(["fields": .list([.record(["kind": .string("wind")])])]), trust: .app) { _ in }
        XCTAssertTrue(core.physicsAwake)
    }

    func testIsAttached() throws {
        let doc1 = try LoomCompiler.compile("Scene3D { Mesh(.box).id(\"alpha\") }")
        let doc2 = try LoomCompiler.compile("Scene3D { Mesh(.box).id(\"beta\") }")
        let rt1 = LoomTestPage(document: doc1, trust: .app)
        let rt2 = LoomTestPage(document: doc2, trust: .app)
        let root1 = try XCTUnwrap(rt1.root)
        let root2 = try XCTUnwrap(rt2.root)

        let child = try XCTUnwrap(root1.children.first)
        XCTAssertTrue(SceneRuntime3D.isAttached(child, to: root1))
        XCTAssertFalse(SceneRuntime3D.isAttached(child, to: root2))
    }

    func testPanelPointerHitThrough() throws {
        let doc = try LoomCompiler.compile("""
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), gravity: [0, 0, 0], shadows: false) {
            Panel3D(.texture, width: 1) { Button("A") {} }.hoverable(false)
            Panel3D(.texture, width: 1) { Button("B") {} }
        }
        """)
        let runtime = LoomTestPage(document: doc, trust: .app)
        let container = try XCTUnwrap(runtime.root)
        container.frame = CGRect(x: 0, y: 0, width: 100, height: 100)
        let core = SceneRuntime3D()
        let panels = container.children.filter { $0.style.panel3d != .null }
        XCTAssertTrue(core.letsPointerThrough(try XCTUnwrap(panels[0].children.first), stoppingAt: container))
        XCTAssertFalse(core.isCovered(by: panels[0].children.first, container: container))
        XCTAssertTrue(core.isCovered(by: panels[1].children.first, container: container))
    }
}
