import AppKit
import LoomCompiler
@testable import LoomCore
import LoomModelPayload
import LoomUI
import Metal
import simd
import XCTest
@testable import Loom3D

final class MorphMetalTests: Loom3DTestCase {
    private func face(skinned: Bool) -> ModelPreviewPayload {
        let side = 24
        var positions: [Float] = [], normals: [Float] = [], indices: [UInt32] = [], moves: [Float] = [], turns: [Float] = []
        for y in 0 ... side {
            for x in 0 ... side {
                let u = Float(x) / Float(side) * 2 - 1, v = Float(y) / Float(side) * 2 - 1
                let height = cos(u * .pi / 2) * cos(v * .pi / 2)
                let slope = SIMD3(sin(u * .pi / 2) * cos(v * .pi / 2), cos(u * .pi / 2) * sin(v * .pi / 2), 0) * (.pi / 2)
                positions += [u, v, 0]
                normals += [0, 0, 1]
                moves += [0, 0, height]
                turns += [slope.x, slope.y, 0]
            }
        }
        for y in 0 ..< side {
            for x in 0 ..< side {
                let a = UInt32(y * (side + 1) + x), b = a + UInt32(side) + 1
                indices += [a, a + 1, b + 1, a, b + 1, b]
            }
        }
        let count = positions.count / 3
        let mesh = ModelPreviewPayload.Mesh(positions: positions, normals: normals, texcoords: [], indices: indices, material: 0,
                                            jointIndices: skinned ? [UInt16](repeating: 0, count: count * 4) : [],
                                            jointWeights: skinned ? (0 ..< count * 4).map { $0 % 4 == 0 ? 1 : 0 } : [],
                                            morphTargets: [.init(positions: moves, normals: turns)], morphWeights: [0])
        let material = ModelPreviewPayload.Material(color: SIMD4(0.8, 0.7, 0.6, 1), metalness: 0, roughness: 0.6, texture: -1, lighting: .physicallyBased, isDoubleSided: true)
        return ModelPreviewPayload(meshes: [mesh], materials: [material], textures: [], skeleton: skinned ? .init(joints: [.init(name: "root", parentIndex: -1)]) : nil,
                                   morphClips: [.init(name: "breathe", duration: 1, tracks: [.init(meshIndex: 0, times: [0, 1], weights: [0, 1])])])
    }

    private func difference(_ a: [UInt8], _ b: [UInt8]) -> Double {
        zip(a, b).reduce(0) { $0 + abs(Double($1.0) - Double($1.1)) } / Double(max(1, a.count))
    }

    func testMorphedModelsBendWithTheirShadows() throws {
        for skinned in [false, true] {
            let name = "morph-metal-\(skinned)"
            Loom3D.registerModel(name: name, payload: face(skinned: skinned))
            defer { Loom3D.unregisterModel(name: name) }
            func source(_ left: Double, _ right: Double) -> String {
                """
                Scene3D(camera: .ortho(size: 5, position: [3, 4, 6], target: [0, 0, 0]), background: "#203040", shadows: true) {
                    Light(.ambient, intensity: 0.4)
                    Light(.directional, intensity: 0.9, direction: [-1, -0.6, -0.5])
                    Model("\(name)").position([-1.1, 0, 0]).play("breathe", loop: false).time(\(left)).speed(0)
                    Model("\(name)").position([1.1, 0, 0]).play("breathe", loop: false).time(\(right)).speed(0)
                    Mesh(.box).size([6, 4, 0.2]).position([0, 0, -0.4]).material(.lambert("#90a0b0"))
                }.frame(width: 160, height: 160)
                """
            }
            let flat = try metalPicture(source(0, 0)), bent = try metalPicture(source(1, 0.4)), swapped = try metalPicture(source(0.4, 1))
            XCTAssertGreaterThan(difference(bent, flat), 3)
            XCTAssertGreaterThan(difference(bent, swapped), 1)
        }
    }

    func testLinearScenesMorph() throws {
        let name = "morph-metal-linear"
        Loom3D.registerModel(name: name, payload: face(skinned: false))
        defer { Loom3D.unregisterModel(name: name) }
        func picture(_ time: Double) throws -> [UInt8] {
            try metalPicture("""
            Scene3D(camera: .ortho(size: 3, position: [3, 4, 6], target: [0, 0, 0]), background: "#203040", shadows: false, linear: true) {
                Light(.ambient, intensity: 0.4)
                Light(.point, intensity: 6).position([-2, 2, 2])
                Model("\(name)").play("breathe", loop: false).time(\(time)).speed(0)
            }.frame(width: 160, height: 160)
            """)
        }
        let flat = try picture(0), bent = try picture(1)
        XCTAssertGreaterThan(difference(bent, flat), 1)
    }
}
