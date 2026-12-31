@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ScenePhysicsTests: SceneTestCase {
    override var size: CGSize { CGSize(width: 96, height: 96) }

    func testAppearanceCommandsAndFixedTicksStayWithTheRightScene() throws {
        let screen = try open("""
        import g3d
        state extra = false
        state mass = 0.0
        state elapsed = 0.0
        state x = 0.0
        state y = 0.0
        state ticks = 0
        on fixedTick(dt) {
            let b = g3d.body("pod")
            g3d.force("pod", [0, 9.81 * b.mass, 0])
            elapsed = g3d.fixedTime()
            x = b.position[0]
            y = b.position[1]
            ticks += 1
        }
        VStack(spacing: 0) {
            if extra { Scene3D { Mesh(.box) }.frame(width: 96, height: 24) }
            Scene3D(shadows: false) {
                Mesh(.sphere).position([0, 1, 0]).body3d(.custom, mass: 2).id("pod")
            }.frame(width: 96, height: 64).onAppear {
                mass = g3d.body("pod").mass
                g3d.push("pod", 3, 0, 0)
            }
        }
        """)
        XCTAssertEqual(screen.runtime.value(of: "mass")?.asDouble ?? 0, 2, accuracy: 0.001)
        for step in 1...20 {
            if step == 11 { screen.runtime.set("extra", .bool(true)) }
            screen.frame(screen.size, scale: 1, time: Double(step) / 60)
        }
        XCTAssertEqual(screen.runtime.value(of: "ticks")?.asInt, 20)
        XCTAssertEqual(screen.runtime.value(of: "elapsed")?.asDouble ?? 0, 20.0 / 60, accuracy: 0.001)
        XCTAssertGreaterThan(screen.runtime.value(of: "x")?.asDouble ?? 0, 0.7)
        XCTAssertEqual(screen.runtime.value(of: "y")?.asDouble ?? 0, 1, accuracy: 0.001)
    }

    func testAClickSendsTheCharacterToThePointWithTheCameraBehindIt() throws {
        let screen = try open("""
        import g3d
        state path = 0
        on arrive3d(id) { emit("arrived", id) }
        VStack(spacing: 0) {
            Scene3D(camera: .follow("hero", offset: [0, 6, 10], deadZone: [2, 0, 2], shake: 0.4), shadows: false) {
                Mesh(.plane).size([30, 1, 30]).navmesh().body3d(.static)
                Mesh(.cylinder).position([0, 1, 0]).body3d(.character).id("hero")
            }.frame(width: 96, height: 76).onAppear { path = count(g3d.navPath(0, 0, 0, 8, 0, -8) ?? []) }
            Rect().fill("#ffffff").frame(width: 96, height: 20).onTap { g3d.navigate("hero", 8, 0, -8); g3d.cameraShake(0.6) }
        }
        """)
        events = []
        let scenes = try XCTUnwrap(screen.scenes)
        func play(_ seconds: Int) {
            let start = screen.clock.advanced
            for step in 1...(60 * 240) where step <= 60 * seconds || scenes.isRunning {
                screen.clock.advance(to: start + Double(step) / 60)
                screen.frame(screen.size, scale: 1, time: screen.clock.advanced)
            }
        }
        XCTAssertEqual(screen.runtime.value(of: "path"), .int(2))
        play(2)
        XCTAssertFalse(scenes.isRunning)
        let resting = try XCTUnwrap(scenes.picture(0)).pixels
        screen.click(CGPoint(x: 48, y: 86))
        screen.frame(screen.size, scale: 1, time: screen.clock.advanced)
        XCTAssertTrue(scenes.isRunning)
        play(8)
        XCTAssertEqual(events, ["arrived hero"])
        XCTAssertFalse(scenes.isRunning)
        XCTAssertFalse(try XCTUnwrap(scenes.picture(0)).pixels == resting)
    }
}
