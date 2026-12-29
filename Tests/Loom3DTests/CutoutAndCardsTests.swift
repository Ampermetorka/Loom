import AppKit
import simd
import XCTest
@testable import Loom3D
import LoomCompiler
import LoomCore
import LoomModelPayload
import LoomUI

final class CutoutAndCardsTests: Loom3DTestCase {
    static func luma(_ p: [UInt8], _ i: Int) -> Int { Int(p[i * 4]) + Int(p[i * 4 + 1]) + Int(p[i * 4 + 2]) }

    func testCutoutDropsTheFillInDrawingAndShadows() throws {
        func scene(_ cutout: Double) -> String {
            """
            Scene3D(camera: .perspective(fov: 40, position: [0, 5, 6], target: [0, 0, 0]), background: "#000000") {
                Light(.ambient, intensity: 0.4)
                Light(.directional, intensity: 1, direction: [0, -1, 1])
                Mesh(.plane).size([20, 1, 20]).color("#c0c0c0")
                Mesh(.plane).size([3, 1, 3]).position([0, 1.5, 0]).castShadow(true).material(.glyphs("#ff4040", alphabet: "#", scale: 4, fill: 0.2, cutout: \(cutout)))
            }.frame(width: 240, height: 180)
            """
        }
        guard let solid = try Ascii3DTests.render(scene(0), size: CGSize(width: 240, height: 180)),
              let cut = try Ascii3DTests.render(scene(0.5), size: CGSize(width: 240, height: 180)) else { throw XCTSkip("Metal unavailable") }
        var red = 0, cutRed = 0, groundThrough = 0
        for i in 0..<(solid.width * solid.height) {
            let r = Int(solid.pixels[i * 4 + 2]), g = Int(solid.pixels[i * 4 + 1])
            if r > g + 20 { red += 1 }
            let cr = Int(cut.pixels[i * 4 + 2]), cg = Int(cut.pixels[i * 4 + 1])
            if cr > cg + 20 { cutRed += 1 }
            if r > g + 20, abs(cr - cg) < 12, cg > 40 { groundThrough += 1 }
        }
        XCTAssertLessThan(cutRed, red * 2 / 3, "the fill between glyphs is cut away")
        XCTAssertGreaterThan(groundThrough, red / 5, "the ground shows through the holes")
        let c = solid.plugin.viewProj * F4(0, 0, 2.4, 1)
        let cx = Int((c.x / c.w + 1) / 2 * Float(solid.width)), cy = Int((1 - c.y / c.w) / 2 * Float(solid.height))
        func ground(_ f: (pixels: [UInt8], width: Int, height: Int, plugin: LoomScenePlugin, cpuMs: Double)) -> Int {
            var lit = 0
            for y in max(0, cy - 12)..<min(f.height, cy + 12) { for x in max(0, cx - 20)..<min(f.width, cx + 20) where Self.luma(f.pixels, y * f.width + x) > 500 { lit += 1 } }
            return lit
        }
        XCTAssertGreaterThan(ground(cut), ground(solid) + 60, "light passes through the cut-out shadow too")
    }

    static func cardPayload() -> ModelPreviewPayload {
        var positions: [Float] = [], normals: [Float] = [], indices: [UInt32] = [], cards: [Float] = []
        for (k, centre) in [F3(0, 1, 0), F3(1.2, 1, 0)].enumerated() {
            let base = UInt32(k * 4)
            for (ox, oy) in [(-0.4, -0.4), (0.4, -0.4), (0.4, 0.4), (-0.4, 0.4)] as [(Float, Float)] {
                positions += [centre.x, centre.y, centre.z]
                normals += [0, 1, 0]
                cards += [ox, oy]
            }
            indices += [base, base + 1, base + 2, base, base + 2, base + 3]
        }
        let mesh = ModelPreviewPayload.Mesh(positions: positions, normals: normals, texcoords: [], indices: indices, material: 0, name: "crown.leaves", cards: cards)
        let material = ModelPreviewPayload.Material(color: SIMD4(0.3, 0.9, 0.4, 1), metalness: 0, roughness: 1, texture: -1, lighting: .constant, isDoubleSided: false)
        return ModelPreviewPayload(meshes: [mesh], materials: [material], textures: [], skeleton: nil, animations: [])
    }

    func testCardsFaceTheCameraFromEveryAngle() throws {
        let decoded = try ModelPreviewPayload.decode(Self.cardPayload().encoded(), limits: .standard)
        XCTAssertEqual(decoded.meshes[0].cards.count, 16, "card offsets survive the payload")
        XCTAssertThrowsError(try ModelPreviewPayload.decode({ var p = Self.cardPayload(); p.meshes[0].cards[0] = 99; return p.encoded() }(), limits: .standard))
        ModelLibrary.register(name: "cards.glb", payload: decoded)
        func area(_ camera: String) throws -> Int? {
            guard let f = try Ascii3DTests.render("""
                Scene3D(camera: \(camera), background: "#000000", shadows: false) {
                    Model("cards.glb")
                }.frame(width: 240, height: 180)
                """, size: CGSize(width: 240, height: 180)) else { return nil }
            return (0..<(f.width * f.height)).filter { Self.luma(f.pixels, $0) > 60 }.count
        }
        guard let front = try area(".perspective(fov: 40, position: [0.6, 1, 6], target: [0.6, 1, 0])"),
              let top = try area(".perspective(fov: 40, position: [0.6, 7, 0.01], target: [0.6, 1, 0])"),
              let side = try area(".perspective(fov: 40, position: [6.6, 1, 0], target: [0.6, 1, 0])") else { throw XCTSkip("Metal unavailable") }
        XCTAssertGreaterThan(front, 500)
        XCTAssertEqual(Double(top), Double(front), accuracy: Double(front) * 0.25, "seen from above the cards are as big as from the front")
        XCTAssertGreaterThan(side, front / 3, "edge-on they still face the camera (overlapping)")
        let asset = try XCTUnwrap(ModelLibrary.asset(named: "cards.glb", trust: .app))
        XCTAssertTrue(asset.submeshes[0].hasCards)
        XCTAssertLessThanOrEqual(asset.submeshes[0].lo.x, -0.4, "bounds include the card size")
    }
}
