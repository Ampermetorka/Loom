@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import XCTest

final class SceneDriverAsciiTests: XCTestCase {
    private func sync(_ runtime: LoomTestPage, _ driver: SceneDriver3D) throws {
        let container = try runtime.scene3D(101, 83)
        driver.sync(container)
    }

    func testTheAsciiPassSkipsEmitterSpritesAndReleasesTheirClock() throws {
        let document = try LoomCompiler.compile("""
        state effect = false
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) {
            Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6)
        }.ascii(effect, cell: [8, 12], animate: false).frame(width: 101, height: 83)
        """)
        let runtime = LoomTestPage(document: document, trust: .app)
        let driver = SceneDriver3D(trust: .app)
        driver.glyphMask = { _, w, h, _ in Array(repeating: 0, count: w * h) }
        let spark = try XCTUnwrap(SceneSprite3D(width: 1, height: 1, bgra: [0, 0, 255, 255]))
        var requests = 0
        for enabled in [false, true, false] {
            runtime.set("effect", .bool(enabled))
            try sync(runtime, driver)
            let before = requests
            XCTAssertTrue(driver.draw(width: 101, height: 83) { _ in
                requests += 1
                return spark
            })
            XCTAssertEqual(requests - before, enabled ? 0 : 1)
            XCTAssertEqual(driver.wantsClock, !enabled)
        }
    }
}
