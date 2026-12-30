@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import XCTest

final class SceneDriverPhysicsTests: XCTestCase {
    private func attach(_ source: String, to driver: SceneDriver3D) throws -> LoomTestPage {
        let runtime = LoomTestPage(document: try LoomCompiler.compile(source), trust: .app)
        try sync(runtime, driver)
        return runtime
    }

    private func sync(_ runtime: LoomTestPage, _ driver: SceneDriver3D) throws {
        let container = try runtime.scene3D(96)
        driver.sync(container)
    }

    func testAKinematicBodyWaitsForPositionChangesInsteadOfSpinningTheClock() throws {
        let driver = SceneDriver3D(trust: .app)
        let runtime = try attach("""
        state x = 0.0
        Scene3D { Mesh(.box).position([x, 0, 0]).body3d(.kinematic).id("platform") }
        """, to: driver)
        for _ in 0..<300 { driver.advance(1.0 / 60) }
        XCTAssertFalse(driver.wantsClock)
        runtime.set("x", .double(2))
        try sync(runtime, driver)
        XCTAssertTrue(driver.wantsClock)
    }
}
