@testable import Loom3D
import LoomModelPayload
import LoomSIMD
import XCTest

final class RigPoseTests: XCTestCase {
    private func payload(_ joints: [ModelPreviewPayload.Joint]) -> ModelPreviewPayload {
        let mesh = ModelPreviewPayload.Mesh(positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], normals: [], texcoords: [], indices: [0, 1, 2], material: -1)
        return .init(meshes: [mesh], materials: [], textures: [], skeleton: .init(joints: joints),
                     animations: [.init(name: "walk", duration: 1, tracks: [])])
    }

    private func fixtureAsset() throws -> Model3DAsset {
        try Model3DAsset(id: "rig-edges", payload: payload([
            .init(name: "hips", parentIndex: -1),
            .init(name: "thigh", parentIndex: 0, bindTranslation: F3(0, 1, 0)),
            .init(name: "shin", parentIndex: 1, bindTranslation: F3(0, -0.5, 0.125)),
            .init(name: "foot", parentIndex: 2, bindTranslation: F3(0, -0.5, -0.125)),
            .init(name: "head", parentIndex: 0, bindTranslation: F3(0, 1.5, 0)),
            .init(name: "scarf", parentIndex: 4, bindTranslation: F3(0, 0, -0.25)),
        ]))
    }

    func testSpringUpdateWaitsForPendingRebind() throws {
        let asset = try fixtureAsset()
        var spec = RigSpec(springs: [.init(joints: ["head", "scarf"]), .init(joints: ["thigh", "shin"])])
        let rig = CharacterRig3D(spec: spec)
        rig.bind(asset)
        XCTAssertEqual(rig.chains.count, 2)

        spec.springs.removeLast()
        rig.update(spec: spec)
        spec.springs[0].damping = 0.8
        rig.update(spec: spec)
        rig.bind(asset)

        XCTAssertEqual(rig.chains.count, 1)
        XCTAssertEqual(try XCTUnwrap(rig.chains.first).spec.damping, 0.8)
    }

    func testRigRetriesBindingTheSameAssetAfterRefusal() throws {
        let asset = try fixtureAsset()
        var spec = RigSpec(springs: [.init(joints: ["head", "scarf"], damping: 2)])
        let rig = CharacterRig3D(spec: spec)
        rig.bind(asset)
        XCTAssertTrue(rig.chains.isEmpty)

        spec.springs[0].damping = 0.4
        rig.update(spec: spec)
        rig.bind(asset)

        XCTAssertEqual(rig.chains.count, 1)
        XCTAssertEqual(try XCTUnwrap(rig.chains.first).spec.damping, 0.4)
    }

    func testReleaseBeforePendingRebindRestoresOnlyThePlayerThatWasPaused() throws {
        let asset = try fixtureAsset()
        let player = AnimationPlayer3D(asset: asset)
        let replacement = AnimationPlayer3D(asset: asset)
        let rig = CharacterRig3D(spec: RigSpec(locomotion: .init(walk: "walk")))
        rig.step(node: .init(instance: M3D.identity, position: .zero), player: player, dt: 1 / 60, docClip: nil)
        XCTAssertEqual(player.speed, 0)

        rig.update(spec: RigSpec(locomotion: .init(walk: "run")))
        replacement.setSpeed(2.5)
        rig.releaseLocomotion(speed: nil, player: replacement)
        XCTAssertEqual(replacement.speed, 2.5)
        rig.releaseLocomotion(speed: nil, player: player)
        XCTAssertEqual(player.speed, 1)
    }

    func testRejectedRigRebindKeepsMotionHistoryWithoutManagingTheNewPlayer() throws {
        let player = AnimationPlayer3D(asset: try fixtureAsset())
        let nextPlayer = AnimationPlayer3D(asset: try fixtureAsset())
        var spec = RigSpec(springs: [.init(joints: ["head", "scarf"])], locomotion: .init(walk: "walk"))
        let rig = CharacterRig3D(spec: spec)
        func step(_ x: Float, player: AnimationPlayer3D) {
            rig.step(node: .init(instance: M3D.identity, position: F3(x, 0, 0)), player: player, dt: 1 / 60, docClip: nil)
        }
        let positions: [Float] = [0, 0.05, 0.1, 0.15]
        for x in positions { step(x, player: player) }
        let previousSpeed = rig.speed
        XCTAssertGreaterThan(previousSpeed, 0)

        spec.springs = [.init(joints: ["thigh", "shin"], damping: 2)]
        rig.update(spec: spec)
        nextPlayer.setSpeed(2.5)
        step(9, player: nextPlayer)
        XCTAssertEqual(nextPlayer.speed, 2.5)
        rig.releaseLocomotion(speed: nil, player: nextPlayer)
        XCTAssertEqual(nextPlayer.speed, 2.5)
        XCTAssertEqual(rig.speed, previousSpeed)
        XCTAssertTrue(rig.chains.isEmpty)

        spec.springs[0].damping = 0.4
        rig.update(spec: spec)
        step(0.2, player: nextPlayer)
        XCTAssertGreaterThan(rig.speed, previousSpeed)
        XCTAssertEqual(nextPlayer.clipName, "walk")
        XCTAssertEqual(try XCTUnwrap(rig.chains.first).spec.damping, 0.4)
        rig.releaseLocomotion(speed: 0.75, player: nextPlayer)
        XCTAssertEqual(nextPlayer.speed, 0.75)
    }
}
