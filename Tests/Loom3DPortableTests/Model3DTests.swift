import LoomCompiler
import LoomCore
import LoomModelPayload
import LoomSIMD
import XCTest
@testable import Loom3D

final class Model3DTests: XCTestCase {
    private func twoBonePayload() -> ModelPreviewPayload {
        let j0 = ModelPreviewPayload.Joint(
            name: "base",
            parentIndex: -1,
            bindTranslation: SIMD3(0, 0, 0),
            bindRotation: SIMD4(0, 0, 0, 1),
            bindScale: SIMD3(1, 1, 1),
            inverseBindMatrix: matrix_identity_float4x4
        )
        var inv1 = matrix_identity_float4x4
        inv1.columns.3 = SIMD4(0, -1, 0, 1)
        let j1 = ModelPreviewPayload.Joint(
            name: "tip",
            parentIndex: 0,
            bindTranslation: SIMD3(0, 1, 0),
            bindRotation: SIMD4(0, 0, 0, 1),
            bindScale: SIMD3(1, 1, 1),
            inverseBindMatrix: inv1
        )
        let mesh = ModelPreviewPayload.Mesh(
            positions: [0, 0, 0, 0.5, 1, 0, 0, 2, 0],
            normals: [0, 0, 1, 0, 0, 1, 0, 0, 1],
            texcoords: [0, 0, 0.5, 0.5, 0, 1],
            indices: [0, 1, 2],
            material: -1,
            jointIndices: [0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0],
            jointWeights: [1, 0, 0, 0, 0.5, 0.5, 0, 0, 1, 0, 0, 0]
        )
        let q0 = SIMD4<Float>(0, 0, 0, 1)
        let q90 = simd_quatf(angle: .pi / 2, axis: SIMD3(0, 0, 1)).vector
        let qNeg90 = simd_quatf(angle: -.pi / 2, axis: SIMD3(0, 0, 1)).vector
        let clipBend = ModelPreviewPayload.AnimationClip(
            name: "bend",
            duration: 1.0,
            tracks: [
                ModelPreviewPayload.AnimationTrack(
                    jointIndex: 1,
                    times: [0, 1.0],
                    translations: [0, 1, 0, 0, 1, 0],
                    rotations: [q0.x, q0.y, q0.z, q0.w, q90.x, q90.y, q90.z, q90.w],
                    scales: [1, 1, 1, 1, 1, 1]
                )
            ],
            events: [
                ModelPreviewPayload.AnimationEvent(time: 0.25, name: "quarter"),
                ModelPreviewPayload.AnimationEvent(time: 0.75, name: "threeQuarter"),
            ]
        )
        let clipReverse = ModelPreviewPayload.AnimationClip(
            name: "reverse",
            duration: 1.0,
            tracks: [
                ModelPreviewPayload.AnimationTrack(
                    jointIndex: 1,
                    times: [0, 1.0],
                    translations: [0, 1, 0, 0, 1, 0],
                    rotations: [qNeg90.x, qNeg90.y, qNeg90.z, qNeg90.w, qNeg90.x, qNeg90.y, qNeg90.z, qNeg90.w],
                    scales: [1, 1, 1, 1, 1, 1]
                )
            ]
        )
        let clipLift = ModelPreviewPayload.AnimationClip(
            name: "lift",
            duration: 1.0,
            tracks: [
                ModelPreviewPayload.AnimationTrack(
                    jointIndex: 0,
                    times: [0, 1.0],
                    translations: [0, 2, 0, 0, 2, 0]
                )
            ]
        )
        return ModelPreviewPayload(
            meshes: [mesh],
            materials: [],
            textures: [],
            skeleton: ModelPreviewPayload.Skeleton(joints: [j0, j1]),
            animations: [clipBend, clipReverse, clipLift]
        )
    }

    func testEncodedAndDirectModelLoadsHonorTheSameLimits() throws {
        let payload = twoBonePayload()
        let encoded = payload.encoded()
        let directlyLoaded = try Model3DAsset(id: "fixture", payload: payload)
        let decoded = try Model3DAsset(id: "fixture", data: encoded)
        XCTAssertEqual(decoded.lo, directlyLoaded.lo)
        XCTAssertEqual(decoded.hi, directlyLoaded.hi)
        XCTAssertEqual(decoded.totalTriangles, directlyLoaded.totalTriangles)
        XCTAssertEqual(decoded.clips.map(\.name), directlyLoaded.clips.map(\.name))

        var limits = ModelPreviewLimits.standard
        limits.maxVertices = 2
        XCTAssertThrowsError(try Model3DAsset(id: "fixture", payload: payload, limits: limits)) {
            XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded)
        }
        XCTAssertThrowsError(try Model3DAsset(id: "fixture", data: encoded, limits: limits)) {
            XCTAssertEqual($0 as? ModelPreviewPayloadError, .limitExceeded)
        }
    }

    func testSkinningMathRigidTwoBoneElbowAndFourJointWeights() throws {
        let asset = try Model3DAsset(id: "two_bone", payload: twoBonePayload(), limits: .standard)
        let player = AnimationPlayer3D(asset: asset)

        player.play(clip: "bend", loop: false)
        player.setTime(0)
        player.evaluatePose()
        let vTip = F3(0, 2, 0)
        let (p0, _) = AnimationPlayer3D.skinPoint(vTip, normal: F3(1, 0, 0), joints: SIMD4(1, 0, 0, 0), weights: F4(1, 0, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(p0.x, 0, accuracy: 1e-4)
        XCTAssertEqual(p0.y, 2, accuracy: 1e-4)
        XCTAssertEqual(p0.z, 0, accuracy: 1e-4)

        player.setTime(1.0)
        player.evaluatePose()
        let (pBase, _) = AnimationPlayer3D.skinPoint(F3(0, 0, 0), normal: F3(0, 0, 1), joints: SIMD4(0, 0, 0, 0), weights: F4(1, 0, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(pBase.x, 0, accuracy: 1e-4)
        XCTAssertEqual(pBase.y, 0, accuracy: 1e-4)

        let (pBentTip, nBentTip) = AnimationPlayer3D.skinPoint(F3(0, 2, 0), normal: F3(1, 0, 0), joints: SIMD4(1, 0, 0, 0), weights: F4(1, 0, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(pBentTip.x, -1, accuracy: 1e-4)
        XCTAssertEqual(pBentTip.y, 1, accuracy: 1e-4)
        XCTAssertEqual(pBentTip.z, 0, accuracy: 1e-4)
        XCTAssertEqual(nBentTip.x, 0, accuracy: 1e-4)
        XCTAssertEqual(nBentTip.y, 1, accuracy: 1e-4)

        let (pMid, _) = AnimationPlayer3D.skinPoint(F3(0.5, 1, 0), normal: F3(0, 0, 1), joints: SIMD4(0, 1, 0, 0), weights: F4(0.5, 0.5, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(pMid.x, 0.25, accuracy: 1e-4)
        XCTAssertEqual(pMid.y, 1.25, accuracy: 1e-4)
        XCTAssertEqual(pMid.z, 0, accuracy: 1e-4)

        var m0 = matrix_identity_float4x4; m0.columns.3 = F4(1, 0, 0, 1)
        var m1 = matrix_identity_float4x4; m1.columns.3 = F4(0, 2, 0, 1)
        var m2 = matrix_identity_float4x4; m2.columns.3 = F4(0, 0, 3, 1)
        var m3 = matrix_identity_float4x4; m3.columns.3 = F4(4, 4, 4, 1)
        let (p4, _) = AnimationPlayer3D.skinPoint(F3(0, 0, 0), normal: F3(0, 1, 0), joints: SIMD4(0, 1, 2, 3), weights: F4(0.4, 0.3, 0.2, 0.1), skinMatrices: [m0, m1, m2, m3])
        XCTAssertEqual(p4.x, 0.8, accuracy: 1e-4)
        XCTAssertEqual(p4.y, 1.0, accuracy: 1e-4)
        XCTAssertEqual(p4.z, 1.0, accuracy: 1e-4)
    }

    func testPlaybackControlsLoopClampSpeedReverseAndStop() throws {
        let asset = try Model3DAsset(id: "two_bone", payload: twoBonePayload(), limits: .standard)
        let player = AnimationPlayer3D(asset: asset)

        player.play(clip: "bend", loop: true)
        player.advance(dt: 1.3)
        XCTAssertEqual(player.time, 0.3, accuracy: 1e-4)
        XCTAssertTrue(player.playing)

        player.setSpeed(2.0)
        player.advance(dt: 0.2)
        XCTAssertEqual(player.time, 0.7, accuracy: 1e-4)

        player.setSpeed(-1.0)
        player.advance(dt: 0.9)
        XCTAssertEqual(player.time, 0.8, accuracy: 1e-4)

        player.play(clip: "bend", loop: false)
        player.setSpeed(1.0)
        player.advance(dt: 2.0)
        XCTAssertEqual(player.time, 1.0, accuracy: 1e-4)
        XCTAssertFalse(player.playing)

        player.play(clip: "bend", loop: true)
        player.stop()
        XCTAssertFalse(player.playing)
        player.advance(dt: 0.5)
        XCTAssertEqual(player.time, 0, accuracy: 1e-4)
    }

    func testLoopingClipWithOnlyCustomEventsEmitsAcrossWrap() throws {
        let asset = try Model3DAsset(id: "fixture", payload: DemoCharacter3D.payload())
        let player = AnimationPlayer3D(asset: asset)
        player.setCustomEvents(["": [AnimationEvent3D(time: 0.125, name: "marker")]])
        player.play(clip: "idle", loop: true)
        player.advance(dt: 0.25)
        XCTAssertEqual(player.time, 0.25)
        XCTAssertEqual(player.pendingEvents.map(\.name), ["marker"])

        player.pendingEvents.removeAll()
        player.setTime(1.375)
        player.advance(dt: 0.25)
        XCTAssertEqual(player.time, 0.125)
        XCTAssertEqual(player.pendingEvents.map(\.name), ["marker"])
        XCTAssertEqual(player.pendingEvents.map(\.clip), ["idle"])
    }

    func testCrossFadeBlendingAndMidBlendInterruption() throws {
        let asset = try Model3DAsset(id: "two_bone", payload: twoBonePayload(), limits: .standard)
        let player = AnimationPlayer3D(asset: asset)

        player.play(clip: "bend", loop: false, startTime: 1.0)
        player.evaluatePose()
        let (pA, _) = AnimationPlayer3D.skinPoint(F3(0, 2, 0), normal: F3(0, 0, 1), joints: SIMD4(1, 0, 0, 0), weights: F4(1, 0, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(pA.x, -1, accuracy: 1e-4)

        player.play(clip: "reverse", loop: false, blend: 0.4)
        XCTAssertTrue(player.isBlending)
        player.advance(dt: 0.2)
        player.evaluatePose()
        let (pHalf, _) = AnimationPlayer3D.skinPoint(F3(0, 2, 0), normal: F3(0, 0, 1), joints: SIMD4(1, 0, 0, 0), weights: F4(1, 0, 0, 0), skinMatrices: player.skinMatrices)
        XCTAssertEqual(pHalf.x, 0, accuracy: 1e-3)
        XCTAssertEqual(pHalf.y, 2, accuracy: 1e-3)

        player.play(clip: "lift", loop: false, blend: 0.4)
        XCTAssertTrue(player.isBlending)
        player.evaluatePose()
        let yStart = player.globalPose[0].columns.3.y
        XCTAssertEqual(yStart, 0, accuracy: 1e-3)
        player.advance(dt: 0.2)
        player.evaluatePose()
        let yMid = player.globalPose[0].columns.3.y
        XCTAssertEqual(yMid, 1.0, accuracy: 1e-3)
        player.advance(dt: 0.2)
        player.evaluatePose()
        XCTAssertFalse(player.isBlending)
        XCTAssertEqual(player.globalPose[0].columns.3.y, 2.0, accuracy: 1e-3)
    }

    func testCompletionMetadataIncludesModelAndPlaybackModifiers() {
        let data = LoomCompletionData(libraries: [LoomStandardLibrary.g3d])
        let inScene = "Scene3D(camera: .perspective()) {\n    Mo"
        let views = LoomCompletion.complete(inScene, cursor: inScene.utf16.count, data: data).items.map(\.label)
        XCTAssertTrue(views.contains("Model"), "\(views)")

        let afterModel = "Scene3D(camera: .perspective()) {\n    Model(\"hero.usdz\")."
        let mods = LoomCompletion.complete(afterModel, cursor: afterModel.utf16.count, data: data).items.map(\.label)
        for expected in ["play", "stop", "speed", "time", "attach", "events"] {
            XCTAssertTrue(mods.contains(expected), "missing modifier \(expected)")
        }

        let g3dCode = "import g3d\non go() { g3d."
        let funcs = LoomCompletion.complete(g3dCode, cursor: g3dCode.utf16.count, data: data).items.map(\.label)
        for expected in ["play", "stop", "setSpeed", "setTime", "jointPosition", "clips", "joints"] {
            XCTAssertTrue(funcs.contains(expected), "missing g3d.\(expected)")
        }
    }
}
