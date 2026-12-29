import Foundation
@testable import Loom3D
import LoomModelPayload
import XCTest

final class Morph3DTests: XCTestCase {
    private typealias Payload = ModelPreviewPayload

    private func mesh(rest: [Float] = [0], targets: [Payload.MorphTarget]? = nil) -> Payload.Mesh {
        Payload.Mesh(
            positions: [0, 0, 1, 1, 0, 0, 0, 1, 0], normals: [0, 0, 1, 0, 0, 1, 0, 0, 1], texcoords: [], indices: [0, 1, 2], material: -1,
            morphTargets: targets ?? rest.map { _ in .init(positions: [0, 0, 2, 0, 0, 0, 0, 0, 0]) }, morphWeights: rest
        )
    }

    private func clip(_ name: String, _ times: [Float], _ weights: [Float], duration: Float = 1, mesh: UInt32 = 0) -> Payload.MorphClip {
        .init(name: name, duration: duration, tracks: [.init(meshIndex: mesh, times: times, weights: weights)])
    }

    func testMorphedVerticesAreKeptUntilTheWeightsChange() throws {
        let payload = Payload(meshes: [mesh()], materials: [], textures: [], morphClips: [clip("smile", [0, 1], [0, 1])])
        let player = AnimationPlayer3D(asset: try Model3DAsset(id: "morph", payload: payload))
        XCTAssertNil(player.morphed(submesh: 0))
        player.play(clip: "smile", loop: false)
        XCTAssertFalse(player.isMorphed)
        player.setTime(0.5)
        XCTAssertTrue(player.isMorphed)
        let first = try XCTUnwrap(player.morphed(submesh: 0))
        XCTAssertEqual(first.vertices.map(\.pz), [2, 0, 0])
        let kept = MorphUpload()
        first.upload = kept
        XCTAssertTrue(player.morphed(submesh: 0)?.upload === kept)
        player.setTime(1)
        XCTAssertEqual(player.morphed(submesh: 0)?.vertices.map(\.pz), [3, 0, 0])
        XCTAssertNil(first.upload)
        XCTAssertNil(player.morphed(submesh: 1))
        XCTAssertNil(player.morphed(submesh: -1))
        XCTAssertEqual(player.asset.submeshes[0].vertices.map(\.pz), [1, 0, 0])
    }
}

private final class MorphUpload: ModelUpload3D {}
