import LoomCompiler
import LoomCore
import LoomModelPayload
import LoomSIMD
import XCTest
@testable import Loom3D

final class AnimationLayers3DTests: XCTestCase {
    private func rig() throws -> Model3DAsset {
        let j0 = ModelPreviewPayload.Joint(name: "base", parentIndex: -1)
        var inv1 = matrix_identity_float4x4
        inv1.columns.3 = SIMD4(0, -1, 0, 1)
        let j1 = ModelPreviewPayload.Joint(name: "tip", parentIndex: 0, bindTranslation: SIMD3(0, 1, 0), inverseBindMatrix: inv1)
        let mesh = ModelPreviewPayload.Mesh(positions: [0, 0, 0, 1, 0, 0, 0, 2, 0], normals: [], texcoords: [], indices: [0, 1, 2], material: -1, jointIndices: [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0], jointWeights: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0])
        let q90 = simd_quatf(angle: .pi / 2, axis: SIMD3(0, 0, 1)).vector
        let q0 = SIMD4<Float>(0, 0, 0, 1)
        let bend = ModelPreviewPayload.AnimationClip(name: "bend", duration: 1, tracks: [
            ModelPreviewPayload.AnimationTrack(jointIndex: 1, times: [0, 1], rotations: [q0.x, q0.y, q0.z, q0.w, q90.x, q90.y, q90.z, q90.w]),
        ])
        let lift = ModelPreviewPayload.AnimationClip(name: "lift", duration: 2, tracks: [
            ModelPreviewPayload.AnimationTrack(jointIndex: 0, times: [0, 2], translations: [0, 0, 0, 0, 4, 0]),
        ])
        let twist = ModelPreviewPayload.AnimationClip(name: "twist", duration: 1, tracks: [
            ModelPreviewPayload.AnimationTrack(jointIndex: 1, times: [0, 1], translations: [0, 1, 0, 0, 1, 0], rotations: [q90.x, q90.y, q90.z, q90.w, q90.x, q90.y, q90.z, q90.w]),
        ])
        let payload = ModelPreviewPayload(meshes: [mesh], materials: [], textures: [], skeleton: ModelPreviewPayload.Skeleton(joints: [j0, j1]), animations: [bend, lift, twist])
        return try Model3DAsset(id: "layers", payload: payload)
    }

    private func y(_ p: AnimationPlayer3D, _ j: Int) -> Float { p.globalPose[j].columns.3.y }

    func testLayerWeightBlendsOnlyAnimatedJoints() throws {
        let p = AnimationPlayer3D(asset: try rig())
        p.play(clip: "bend", loop: false)
        p.setTime(1)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 0.5, sync: false)])
        p.setTime(1)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 0, accuracy: 1e-5)
        p.advance(dt: 1)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 1, accuracy: 1e-4)
        let tipX = p.globalPose[1].columns.1.x
        XCTAssertEqual(tipX, -1, accuracy: 1e-4)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 1, sync: false)])
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 2, accuracy: 1e-4, "changing only the weight keeps the layer clock")
        XCTAssertEqual(p.layerCount, 1)
    }

    func testInterruptedBlendAppliesLayersOnce() throws {
        let p = AnimationPlayer3D(asset: try rig())
        p.play(clip: "bend", loop: false)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 1, sync: false, additive: true)])
        p.advance(dt: 1)
        p.play(clip: "twist", blend: 1)
        p.advance(dt: 0.5)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 3, accuracy: 1e-4)
        p.play(clip: "bend", blend: 1)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 3, accuracy: 1e-4)
    }

    func testSyncedLayerFollowsBasePhase() throws {
        let p = AnimationPlayer3D(asset: try rig())
        p.play(clip: "bend")
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 1)])
        p.advance(dt: 0.25)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 1, accuracy: 1e-4)
        p.advance(dt: 0.5)
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 3, accuracy: 1e-4)
    }

    func testJointMaskLimitsLayerToSubtree() throws {
        let asset = try rig()
        let p = AnimationPlayer3D(asset: asset)
        p.play(clip: "bend", loop: false)
        p.setLayers([AnimationLayer3D(clip: "twist", weight: 1, joint: "tip")])
        p.evaluatePose()
        XCTAssertEqual(p.globalPose[1].columns.1.x, -1, accuracy: 1e-4)
        p.setLayers([AnimationLayer3D(clip: "twist", weight: 1, joint: "nope")])
        p.evaluatePose()
        XCTAssertEqual(p.globalPose[1].columns.1.x, 0, accuracy: 1e-4)
        p.setLayers([AnimationLayer3D(clip: "missing", weight: 1)])
        XCTAssertEqual(p.layerCount, 0)
        p.setLayers((0 ..< 9).map { _ in AnimationLayer3D(clip: "lift") })
        XCTAssertEqual(p.layerCount, AnimationPlayer3D.maxLayers)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: .nan)])
        p.evaluatePose()
        XCTAssertEqual(y(p, 0), 0, accuracy: 1e-5)
    }

    func testUnsyncedLayerKeepsModelActiveWhileBaseIsStopped() throws {
        let p = AnimationPlayer3D(asset: try rig())
        p.play(clip: "bend", loop: false)
        p.stop()
        XCTAssertFalse(p.isActive)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 1, joint: "base")])
        XCTAssertTrue(p.isActive)
        p.setLayers([AnimationLayer3D(clip: "lift", weight: 0, joint: "base")])
        XCTAssertFalse(p.isActive)
    }

    func testMixCompileErrorsAndCompletion() {
        let five = "Scene3D(camera: .perspective()) { Model(\"a.glb\")" + String(repeating: ".mix(\"x\")", count: 5) + " }"
        XCTAssertThrowsError(try LoomCompiler.compile(five))
        XCTAssertThrowsError(try LoomCompiler.compile("Scene3D(camera: .perspective()) { Model(\"a.glb\").mix(\"x\", blend: 1) }"))
        XCTAssertThrowsError(try LoomCompiler.compile("Scene3D(camera: .perspective()) { Model(\"a.glb\").mix(weight: 1) }"))
        XCTAssertNoThrow(try LoomCompiler.compile("Scene3D(camera: .perspective()) { Model(\"a.glb\").mix(\"x\", 0.5, joint: \"chest\", sync: true, loop: false) }"))
        let data = LoomCompletionData(libraries: [LoomStandardLibrary.g3d])
        let afterModel = "Scene3D(camera: .perspective()) {\n    Model(\"robot.glb\")."
        let mods = LoomCompletion.complete(afterModel, cursor: afterModel.utf16.count, data: data).items.map(\.label)
        XCTAssertTrue(mods.contains("mix"), "\(mods)")
    }
}
