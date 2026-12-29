@testable import Loom3D
import LoomCompiler
@testable import LoomCore
import XCTest

final class RasterWater3DTests: XCTestCase {
    private func pictures(_ options: String, _ sources: String, _ changes: [(String, Value)] = []) throws -> [[UInt8]] {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        state shown = true
        state x = 0.0
        Scene3D(camera: .ortho(size: 4, position: [0, 8, 0]), shadows: false) {
            Light(.ambient, intensity: 0.3)
            Mesh(.plane).size([4, 1, 4]).material(.water("#80a0ff"\(options)))
            \(sources)
        }.frame(width: 100, height: 100)
        """), trust: .app)
        let driver = SceneDriver3D(trust: .app)
        driver.glyphProvider = { letter, width, height, style in
            guard case .surface = style, let code = letter.utf8.first else { return nil }
            return [UInt8](repeating: code &* 37, count: width * height)
        }
        return try ([nil] + changes).map { change in
            if let (name, value) = change { runtime.set(name, value) }
            driver.sync(try runtime.scene3D(100))
            XCTAssertTrue(driver.draw(width: 100, height: 100))
            return driver.pixels
        }
    }

    func testRipplesFollowTheSourceAndDisappearWhenItHides() throws {
        let ripples = ", ripples: [\"buoy\", \"absent\"]", buoy = "Mesh(.box).size(0.01).position([x, 0, 0]).visible(shown).id(\"buoy\")"
        let seen = try pictures(ripples, buoy, [("x", .double(1)), ("shown", .bool(false))])
        XCTAssertNotEqual(seen[0], try pictures("", buoy)[0])
        XCTAssertGreaterThan(zip(seen[0], seen[1]).filter { $0 != $1 }.count, 400)
        XCTAssertEqual(seen[1], try pictures(ripples, buoy.replacingOccurrences(of: "[x,", with: "[1,"))[0])
        XCTAssertEqual(seen[2], try pictures("", "")[0])
    }

    func testRainFallsOnlyFromShownSources() throws {
        let calm = "Particles3D(count: 6, rings: 0)", rain = "Particles3D(count: 12, rings: 1).visible(shown); " + calm
        let seen = try pictures("", rain, [("shown", .bool(false))]), dry = try pictures("", calm)[0]
        XCTAssertNotEqual(seen[0], dry)
        XCTAssertEqual(seen[1], dry)
    }
}
