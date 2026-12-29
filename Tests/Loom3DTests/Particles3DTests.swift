import AppKit
import simd
import XCTest
@testable import Loom3D
import LoomCompiler
import LoomCore
import LoomUI

final class Particles3DTests: Loom3DTestCase {
    func testTheWeatherModuleCompiles() throws {
        let source = """
        import weather from "loom:weather"
        state level = 0.8
        Scene3D(background: "#000", wetness: weather.wetness(level), mist: weather.mist(level), gust: 2, frost: 0.3, cloudShadows: ["coverage": 0.6, "scale": 14, "darkness": 0.7]) {
            weather.Rain(intensity: level)
            weather.HeavyRain(intensity: level)
            weather.Hail()
            weather.Snow()
            weather.Debris()
            weather.Meteors()
            weather.Fireflies(at: [2, 0.8, 1])
            weather.FallingLeaves()
            weather.Petals()
            weather.Dust()
        }.frame(width: 300, height: 200)
        """
        let view = try loomView(source, width: 300, height: 200)
        view.startSources()
        view.updateNow()
        let scene = try XCTUnwrap(view.plugin(LoomScenePlugin.self)).scene
        scene.rebuildBatches()
        let specs = scene.particleNodes.compactMap(\.particles)
        XCTAssertEqual(specs.count, 11, "every preset is a Particles3D system (heavy rain adds a spray layer)")
        let rain = try XCTUnwrap(specs.first)
        XCTAssertEqual(rain.count, 7200)
        XCTAssertTrue(rain.followCamera && rain.collide && rain.hasSplashes)
        XCTAssertEqual(rain.splashCount, 2)
        XCTAssertEqual(rain.velocityLow.y, -12)
        XCTAssertEqual(rain.rings, 0.8, accuracy: 1e-6)
        XCTAssertTrue(scene.particlesActive)
        XCTAssertEqual(ParticlesSpec3D.budget(.untrusted), 3000)
    }

    static func rainy(_ extra: String = "", clouds: String = "") -> String {
        """
        import weather from "loom:weather"
        Scene3D(camera: .perspective(fov: 45, position: [0, 3, 8], target: [0, 1, 0]), background: "#000000", shadows: false\(clouds)) {
            Light(.ambient, intensity: 0.6)
            Light(.directional, intensity: 0.8, direction: [-0.3, -1, -0.4])
            Mesh(.plane).size([60, 1, 60]).color("#303030")
            \(extra)
        }.frame(width: 240, height: 180)
        """
    }

    func testRainDrawsStreaksAndSplashesDeterministically() throws {
        guard let dry = try Ascii3DTests.render(Self.rainy(), size: CGSize(width: 240, height: 180), time: 1.3),
              let wet = try Ascii3DTests.render(Self.rainy("weather.Rain(intensity: 0.6)"), size: CGSize(width: 240, height: 180), time: 1.3),
              let again = try Ascii3DTests.render(Self.rainy("weather.Rain(intensity: 0.6)"), size: CGSize(width: 240, height: 180), time: 1.3),
              let later = try Ascii3DTests.render(Self.rainy("weather.Rain(intensity: 0.6)"), size: CGSize(width: 240, height: 180), time: 1.45) else {
            throw XCTSkip("Metal unavailable")
        }
        func luma(_ p: [UInt8], _ i: Int) -> Int { Int(p[i * 4]) + Int(p[i * 4 + 1]) + Int(p[i * 4 + 2]) }
        let n = dry.width * dry.height
        var sky = 0, ground = 0
        for i in 0..<n where luma(wet.pixels, i) > luma(dry.pixels, i) + 120 {
            if i / dry.width < dry.height / 3 { sky += 1 } else { ground += 1 }
        }
        XCTAssertGreaterThan(sky, 30, "streaks fall through the air")
        XCTAssertGreaterThan(ground, 30, "and splash on the ground")
        XCTAssertEqual(wet.pixels, again.pixels, "the same time draws the same rain")
        XCTAssertNotEqual(wet.pixels, later.pixels, "it moves with the scene clock")
        XCTAssertTrue(wet.plugin.wantsClock)
    }

    func testCloudShadowsDriftAcrossTheGround() throws {
        let clouds = ", cloudShadows: [\"coverage\": 0.5, \"scale\": 4, \"darkness\": 0.9, \"softness\": 0.2, \"speed\": [3, 0]]"
        guard let clear = try Ascii3DTests.render(Self.rainy(), size: CGSize(width: 240, height: 180), time: 0),
              let a = try Ascii3DTests.render(Self.rainy(clouds: clouds), size: CGSize(width: 240, height: 180), time: 0),
              let b = try Ascii3DTests.render(Self.rainy(clouds: clouds), size: CGSize(width: 240, height: 180), time: 2) else { throw XCTSkip("Metal unavailable") }
        func luma(_ p: [UInt8], _ i: Int) -> Int { Int(p[i * 4]) + Int(p[i * 4 + 1]) + Int(p[i * 4 + 2]) }
        let rows = (a.height / 2)..<a.height
        var shaded = 0, lit = 0, moved = 0
        for y in rows {
            for x in 0..<a.width {
                let i = y * a.width + x
                if luma(a.pixels, i) < luma(clear.pixels, i) - 20 { shaded += 1 } else { lit += 1 }
                if abs(luma(a.pixels, i) - luma(b.pixels, i)) > 20 { moved += 1 }
            }
        }
        XCTAssertGreaterThan(shaded, rows.count * a.width / 6, "clouds shade part of the ground")
        XCTAssertGreaterThan(lit, rows.count * a.width / 6, "and leave the rest in the sun")
        XCTAssertGreaterThan(moved, rows.count * a.width / 10, "their shadows drift")
    }
}
