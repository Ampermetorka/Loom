@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import XCTest

final class DirectionalShadow3DTests: XCTestCase {
    private let driver = SceneDriver3D(trust: .app)

    private func draw(_ runtime: LoomTestPage) throws {
        let container = try runtime.scene3D(100)
        driver.sync(container)
        XCTAssertTrue(driver.draw(width: 100, height: 100))
    }

    private func brightness(_ x: Int, _ y: Int = 50) -> Int {
        Int(driver.pixels[(y * driver.width + x) * 4])
    }

    func testVisibleGeometryGetsTheTriangleBudgetBeforeOffscreenCasters() throws {
        driver.scene.limits.triangles = 12
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 8])) {
            Mesh(.box).position([3, 0, 0])
            Mesh(.box).color("#ffffff")
        }.frame(width: 100, height: 100)
        """), trust: .app)
        try draw(runtime)
        XCTAssertGreaterThan(brightness(50), 90)
    }
}
