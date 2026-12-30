import Foundation
import LoomModelPayload
import XCTest

final class ModelPayloadTests: XCTestCase {
    private typealias Payload = ModelPreviewPayload

    private func mesh(rest: [Float] = [0], targets: [Payload.MorphTarget]? = nil, joint: UInt16? = nil) -> Payload.Mesh {
        Payload.Mesh(
            positions: [0, 0, 1, 1, 0, 0, 0, 1, 0], normals: [0, 0, 1, 0, 0, 1, 0, 0, 1], texcoords: [], indices: [0, 1, 2], material: -1,
            jointIndices: joint.map { j in (0 ..< 12).map { $0 % 4 == 0 ? j : 0 } } ?? [],
            jointWeights: joint == nil ? [] : (0 ..< 12).map { $0 % 4 == 0 ? 1 : 0 },
            morphTargets: targets ?? rest.map { _ in .init(positions: [0, 0, 2, 0, 0, 0, 0, 0, 0]) }, morphWeights: rest
        )
    }

    private func clip(_ name: String, _ weights: [Float], duration: Float = 1, mesh: UInt32 = 0) -> Payload.MorphClip {
        clip(name, [0], weights, duration: duration, mesh: mesh)
    }

    private func clip(_ name: String, _ times: [Float], _ weights: [Float], duration: Float = 1, mesh: UInt32 = 0) -> Payload.MorphClip {
        .init(name: name, duration: duration, tracks: [.init(meshIndex: mesh, times: times, weights: weights)])
    }

    private func payload(_ clips: [Payload.MorphClip], meshes: [Payload.Mesh]? = nil, joints: [String] = [], animations: [Payload.AnimationClip] = []) -> Payload {
        Payload(
            meshes: meshes ?? [mesh()], materials: [], textures: [],
            skeleton: joints.isEmpty ? nil : .init(joints: joints.map { .init(name: $0, parentIndex: -1) }),
            animations: animations, morphClips: clips
        )
    }

    private func full() -> Payload {
        let bent = mesh(rest: [0.5, 0], targets: [
            .init(positions: [0, 0, 2, 0, 0, 0, 0, 0, 0]),
            .init(positions: [0, 0, 1, 3, 0, 0, 0, 0, 0], normals: [0, 0, 0, 0, 1, 0, 0, 0, 0]),
        ], joint: 0)
        let still = Payload.Mesh(positions: mesh().positions, normals: [], texcoords: [], indices: [0, 1, 2], material: -1, name: "still")
        let turned = Payload.Mesh(positions: mesh().positions, normals: mesh().normals, texcoords: [], indices: [2, 1, 0], material: -1,
                                  morphTargets: [.init(normals: [1, 0, 0, 0, 0, 0, 0, 0, 0]), .init()], morphWeights: [0, 1])
        let wave = Payload.AnimationClip(name: "wave", duration: 1, tracks: [.init(jointIndex: 0, times: [0], translations: [1, 0, 0])])
        let tracks: [Payload.MorphTrack] = [.init(meshIndex: 0, times: [0, 0.5], weights: [0, 1, 1, 0]), .init(meshIndex: 2, times: [0], weights: [1, 0])]
        return payload([.init(name: "wave", duration: 0.5, tracks: tracks), clip("blink", [1, 1])],
                       meshes: [bent, still, turned], joints: ["root"], animations: [wave])
    }

    func testMorphsSurviveEncoding() throws {
        for value in [full(), payload([]), payload([clip("smile", [0, 1], [0, 1])])] {
            let data = value.encoded()
            XCTAssertEqual(data.count, value.estimatedEncodedBytes())
            XCTAssertEqual(data[data.startIndex + 4], UInt8(Payload.versionSurfaces))
            let read = try Payload.decode(data, limits: .standard)
            XCTAssertEqual(read, value)
            XCTAssertEqual(read.encoded(), data)
        }
        let plain = payload([], meshes: [mesh(rest: [])])
        XCTAssertFalse(plain.requiresVersion3)
        XCTAssertEqual(plain.encoded()[4], UInt8(Payload.version))
    }

    func testRejectsDamagedMorphBytes() throws {
        let data = full().encoded()
        for count in 0 ..< data.count { XCTAssertThrowsError(try Payload.decode(data.prefix(count), limits: .standard), "\(count)") }
        XCTAssertThrowsError(try Payload.decode(data + [0], limits: .standard))
        var older = data
        older[4] = UInt8(Payload.versionSkinned)
        XCTAssertThrowsError(try Payload.decode(older, limits: .standard))
        for at in 8 ..< data.count - 3 {
            for word: UInt32 in [0xFFFF_FFFF, 0x7FFF_FFFF, 0x7FC0_0000, 0] {
                var damaged = data
                for k in 0 ..< 4 { damaged[at + k] = UInt8(truncatingIfNeeded: word >> (8 * UInt32(k))) }
                guard let read = try? Payload.decode(damaged, limits: .standard) else { continue }
                XCTAssertEqual(try? Payload.decode(read.encoded(), limits: .standard), read, "\(at) \(word)")
            }
        }
    }

    func testRejectsInvalidMorphs() {
        let good = clip("smile", [0, 1], [0, 1])
        XCTAssertNoThrow(try payload([good]).validate(limits: .standard))
        let track = good.tracks[0]
        let bad: [(String, Payload)] = [
            ("weights without targets", payload([], meshes: [mesh(rest: [0], targets: [])])),
            ("short deltas", payload([], meshes: [mesh(targets: [.init(positions: [1, 2, 3])])])),
            ("short normals", payload([], meshes: [mesh(targets: [.init(normals: [1, 2, 3])])])),
            ("nan delta", payload([], meshes: [mesh(targets: [.init(positions: [.nan, 0, 0, 0, 0, 0, 0, 0, 0])])])),
            ("nan rest", payload([], meshes: [mesh(rest: [.nan])])),
            ("mesh out of range", payload([clip("smile", [1], mesh: 1)])),
            ("mesh without targets", payload([good], meshes: [mesh(rest: [])])),
            ("two tracks of a mesh", payload([.init(name: "smile", duration: 1, tracks: [track, track])])),
            ("no tracks", payload([.init(name: "smile", duration: 1, tracks: [])])),
            ("same names", payload([good, good])),
            ("no name", payload([clip("", [1])])),
            ("no keys", payload([clip("smile", [], [])])),
            ("uneven weights", payload([clip("smile", [0, 1], [0, 1, 0])])),
            ("huge weight", payload([clip("smile", [Payload.maxMorphWeight * 2])])),
            ("infinite weight", payload([clip("smile", [.infinity])])),
            ("decreasing times", payload([clip("smile", [1, 0], [0, 1])])),
            ("nan time", payload([clip("smile", [.nan], [0])])),
            ("late key", payload([clip("smile", [0, 2], [0, 1])])),
            ("nan duration", payload([clip("smile", [1], duration: .nan)])),
        ]
        for (what, payload) in bad {
            XCTAssertThrowsError(try payload.validate(limits: .standard), what) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .malformed, what) }
        }
        var limits = ModelPreviewLimits.standard
        limits.maxTotalKeyframes = 1
        XCTAssertThrowsError(try payload([good]).validate(limits: limits)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
        let big = payload([good], meshes: [mesh(rest: [Float](repeating: 0, count: 64))])
        limits = .standard
        limits.maxPayloadBytes = 1024
        XCTAssertThrowsError(try big.validate(limits: limits)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
        let many = payload([], meshes: [mesh(rest: [Float](repeating: 0, count: 65), targets: (0 ..< 65).map { _ in .init() })])
        XCTAssertThrowsError(try many.validate(limits: .standard)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
        XCTAssertThrowsError(try Payload.decode(many.encoded(), limits: .standard)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
    }

    func testEncodedAndDirectModelLoadsHonorTheSameLimits() {
        var limits = ModelPreviewLimits.standard
        limits.maxVertices = 2
        XCTAssertThrowsError(try full().validate(limits: limits)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
        XCTAssertThrowsError(try Payload.decode(full().encoded(), limits: limits)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
    }

    func testSkeletonsWithACycleOrAMissingParentAreRefused() {
        for parents: [Int32] in [[0], [1, 0], [-1, 5], [-2], [1, 2, 0]] {
            let joints = parents.enumerated().map { Payload.Joint(name: "j\($0.offset)", parentIndex: $0.element) }
            let bad = Payload(meshes: [mesh()], materials: [], textures: [], skeleton: .init(joints: joints))
            XCTAssertThrowsError(try bad.validate(limits: .standard), "\(parents)")
            XCTAssertThrowsError(try Payload.decode(bad.encoded(), limits: .standard), "\(parents)")
        }
    }

    func testPayloadRefusesMoreThan65535JointsEvenWithRaisedTrustLimit() {
        var limits = ModelPreviewLimits.standard
        limits.maxJoints = Int(UInt16.max) + 1
        let many = payload([], joints: [String](repeating: "root", count: limits.maxJoints))
        XCTAssertThrowsError(try many.validate(limits: limits)) { XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded) }
    }
}
