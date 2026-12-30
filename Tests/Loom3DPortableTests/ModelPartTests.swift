import LoomModelPayload
import LoomSIMD
import XCTest
@testable import Loom3D

final class ModelPartTests: XCTestCase {
    private static let boxes: [(name: String, center: F3, material: Int32)] = [
        ("entry.a", F3(-2, 0.5, 0), 0),
        ("entry.b", F3(0, 0.5, 0), 1),
        ("entry.c", F3(2, 0.5, 0), 0),
        ("entry.c.top", F3(2, 1.5, 0), 1),
    ]

    private static func payload() -> ModelPreviewPayload {
        let parents: [Int32] = [-1, 0, 0, 0, 3]
        var joints = [ModelPreviewPayload.Joint(name: "root", parentIndex: -1, bindTranslation: .zero, bindRotation: SIMD4(0, 0, 0, 1), bindScale: F3(1, 1, 1), inverseBindMatrix: matrix_identity_float4x4)]
        for (i, b) in boxes.enumerated() {
            joints.append(.init(name: b.name, parentIndex: parents[i + 1], bindTranslation: .zero, bindRotation: SIMD4(0, 0, 0, 1), bindScale: F3(1, 1, 1), inverseBindMatrix: matrix_identity_float4x4))
        }
        var meshes: [ModelPreviewPayload.Mesh] = []
        for material in Int32(0) ... 1 {
            var positions: [Float] = [], normals: [Float] = [], uvs: [Float] = [], indices: [UInt32] = [], jointIndices: [UInt16] = [], weights: [Float] = []
            for (i, b) in boxes.enumerated().reversed() where b.material == material {
                for face in 0 ..< 6 {
                    let axis = face / 2, sign: Float = face % 2 == 0 ? 1 : -1
                    var n = F3.zero
                    n[axis] = sign
                    let u = F3(axis == 0 ? 0 : 1, axis == 0 ? 1 : 0, 0), v = simd_cross(n, u)
                    let base = UInt32(positions.count / 3)
                    for (du, dv) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] as [(Float, Float)] {
                        let p = b.center + (n + u * du + v * dv) * 0.5
                        positions += [p.x, p.y, p.z]
                        normals += [n.x, n.y, n.z]
                        uvs += [0, 0]
                        jointIndices += [UInt16(i + 1), 0, 0, 0]
                        weights += [1, 0, 0, 0]
                    }
                    indices += [base, base + 1, base + 2, base, base + 2, base + 3]
                }
            }
            meshes.append(.init(positions: positions, normals: normals, texcoords: uvs, indices: indices, material: material, jointIndices: jointIndices, jointWeights: weights))
        }
        let materials = [SIMD4<Float>(0.8, 0.3, 0.2, 1), SIMD4<Float>(0.2, 0.6, 0.3, 1)].map {
            ModelPreviewPayload.Material(color: $0, metalness: 0, roughness: 0.6, texture: -1, lighting: .physicallyBased, isDoubleSided: false)
        }
        return ModelPreviewPayload(meshes: meshes, materials: materials, textures: [], skeleton: .init(joints: joints), animations: [])
    }

    func testPartsAreContiguousIndexRangesOfTheirSubtree() throws {
        let asset = try Model3DAsset(id: "parts", payload: Self.payload())
        let original = Self.payload()
        for (sub, mesh) in zip(asset.submeshes, original.meshes) {
            func triangles(_ i: [UInt32]) -> [[UInt32]] { stride(from: 0, to: i.count, by: 3).map { [i[$0], i[$0 + 1], i[$0 + 2]] }.sorted { $0.lexicographicallyPrecedes($1) } }
            XCTAssertEqual(triangles(sub.indices), triangles(mesh.indices), "grouping only reorders whole triangles")
        }
        let a = try XCTUnwrap(asset.part(named: "entry.a"))
        XCTAssertEqual(a.triangles, 12)
        XCTAssertEqual(a.pieces.map(\.submesh), [0])
        XCTAssertEqual(a.lo, F3(-2.5, 0, -0.5))
        XCTAssertEqual(a.hi, F3(-1.5, 1, 0.5))
        let b = try XCTUnwrap(asset.part(named: "entry.b"))
        XCTAssertEqual(b.pieces.map(\.submesh), [1])
        let c = try XCTUnwrap(asset.part(named: "entry.c"))
        XCTAssertEqual(c.triangles, 24, "a node's part includes its children")
        XCTAssertEqual(Set(c.pieces.map(\.submesh)), [0, 1])
        XCTAssertEqual(c.hi.y, 2)
        XCTAssertEqual(try XCTUnwrap(asset.part(named: "root")).triangles, 48)
        XCTAssertNil(asset.part(named: "entry.z"))
        XCTAssertTrue(asset.part(named: "entry.a") === a, "parts are cached per asset")
        for piece in a.pieces + b.pieces + c.pieces {
            let sub = asset.submeshes[piece.submesh]
            XCTAssertEqual(piece.indexStart % 3, 0)
            XCTAssertLessThanOrEqual(piece.indexStart + piece.indexCount, sub.indices.count)
        }
    }
}
