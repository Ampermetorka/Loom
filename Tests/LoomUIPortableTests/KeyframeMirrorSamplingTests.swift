import XCTest
@testable import LoomUI
@testable import LoomCore

final class KeyframeMirrorSamplingTests: XCTestCase {
    func testSampleEmptySingleAndClamped() {
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([], times: nil, at: 0.5), 0)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([7], times: nil, at: 0.25), 7)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([10, 20, 30], times: nil, at: -0.5), 10)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([10, 20, 30], times: nil, at: 0.25), 15)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([10, 20, 30], times: nil, at: 1.5), 30)
    }

    func testSampleWithCustomKeyTimesAndDuplicateTimes() {
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([0, 100, 200], times: [0, 0.2, 1.0], at: 0.1), 50, accuracy: 0.0001)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([0, 100, 200], times: [0, 0.2, 1.0], at: 0.6), 150, accuracy: 0.0001)
        XCTAssertEqual(LoomKeyframeMirrorSampling.sample([1, 2, 3], times: [0.5, 0.5, 1.0], at: 0.5), 1)
    }

    func testTransformPlanFlippedAndUniform() {
        let keyframes = LoomKeyframes(values: ["x": [0, 20], "y": [10, 30], "rotation": [0, 90], "scale": [1, 2]], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        let unflipped = LoomKeyframeMirrorSampling.transformPlan(for: keyframes, flippedSuperview: false)
        XCTAssertNotNil(unflipped)
        XCTAssertNil(unflipped?.track)
        XCTAssertEqual(unflipped?.samples.count, 2)
        XCTAssertEqual(unflipped?.samples[1].x ?? 0, 20, accuracy: 0.0001)
        XCTAssertEqual(unflipped?.samples[1].y ?? 0, -30, accuracy: 0.0001)
        XCTAssertEqual(unflipped?.samples[1].scaleX ?? 0, 2, accuracy: 0.0001)
        XCTAssertEqual(unflipped?.samples[1].scaleY ?? 0, 2, accuracy: 0.0001)
        XCTAssertEqual(unflipped?.samples[1].angleRadians ?? 0, -.pi / 2, accuracy: 0.0001)

        let flipped = LoomKeyframeMirrorSampling.transformPlan(for: keyframes, flippedSuperview: true)
        XCTAssertEqual(flipped?.samples[1].y ?? 0, 30, accuracy: 0.0001)
        XCTAssertEqual(flipped?.samples[1].angleRadians ?? 0, .pi / 2, accuracy: 0.0001)
    }

    func testTransformPlanNonUniformSamplingAndNilWhenAbsent() {
        let noTransform = LoomKeyframes(values: ["opacity": [0, 1]], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        XCTAssertNil(LoomKeyframeMirrorSampling.transformPlan(for: noTransform, flippedSuperview: true))

        let mixed = LoomKeyframes(values: ["x": [0, 100], "scaleX": [1, 2, 3]], times: [0, 0.5, 1.0], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        let plan = LoomKeyframeMirrorSampling.transformPlan(for: mixed, flippedSuperview: true)
        XCTAssertEqual(plan?.samples.count, 3)
        XCTAssertNil(plan?.times)
        XCTAssertEqual(plan?.samples[1].x ?? 0, 50, accuracy: 0.0001)
        XCTAssertEqual(plan?.samples[1].scaleX ?? 0, 2, accuracy: 0.0001)
    }

    func testAMomentLiesBetweenTwoFramesOnTheCurveOfTheWholePose() throws {
        var frames = LoomKeyframes(values: ["x": [0, 20, 60], "scale": [1, 2, 4], "scaleY": [1, 3, 1], "rotation": [0, 90, 180]], times: [0, 0.25, 1], duration: 1, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        frames.trackCurves = ["x": .named("easeIn")]
        let pose = try XCTUnwrap(LoomKeyframeMirrorSampling.transformPlan(for: frames, flippedSuperview: true)), shown = try XCTUnwrap(pose.sample(at: 0.625))
        XCTAssertEqual([shown.x, shown.y, shown.scaleX, shown.scaleY, shown.angleRadians], [40, 0, 3, 5, .pi * 0.75])
        XCTAssertEqual(pose.sample(at: 0), pose.samples[0])
        XCTAssertEqual(pose.sample(at: 1), pose.samples[2])
        frames.values = ["x": [0, 20, 60]]
        XCTAssertLessThan(try XCTUnwrap(LoomKeyframeMirrorSampling.transformPlan(for: frames, flippedSuperview: true)?.sample(at: 0.625)).x, 35)
        (frames.values, frames.times) = (["x": [0, 20, 60], "y": [0, 10]], nil)
        XCTAssertEqual(LoomKeyframeMirrorSampling.transformPlan(for: frames, flippedSuperview: false)?.sample(at: 0.5), LoomKeyframeMirrorSampling.TransformSample(x: 20, y: -5, scaleX: 1, scaleY: 1, angleRadians: 0))
    }

    func testAMaskMovesDownInAFlippedParent() {
        XCTAssertEqual(LoomKeyframeMirrorSampling.maskYSign(flippedSuperview: true, down: 1), 1)
        XCTAssertEqual(LoomKeyframeMirrorSampling.maskYSign(flippedSuperview: true, down: -1), -1)
        XCTAssertEqual(LoomKeyframeMirrorSampling.maskYSign(flippedSuperview: false, down: -1), 1)
    }
}
