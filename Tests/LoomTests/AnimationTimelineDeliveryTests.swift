import LoomCoreAnimation
import XCTest

final class AnimationTimelineDeliveryTests: XCTestCase {
    private let linear = LoomAnimationTiming(kind: .timing("linear"), duration: 1, delay: 0)

    func testRendererAndCompletionSubmissionsWaitForEverySiblingCompletion() {
        var events: [String] = []
        var timeline: LoomAnimationTimeline!
        timeline = LoomAnimationTimeline { updates in
            guard let update = updates.first else { return }
            events.append("render \(update.value)")
            if update.value == 1 {
                timeline.commit(at: 1) {
                    $0.set(update.layer, .positionX, to: 2) { _ in events.append("observer") }
                }
            }
        }
        defer { timeline = nil }
        let layer = timeline.makeLayer()
        timeline.commit(at: 0) {
            $0.set(layer, .positionX, to: 1) { finished in
                XCTAssertTrue(finished)
                events.append("first")
                timeline.commit(at: 2) { $0.set(layer, .positionX, to: 3) }
            }
            $0.set(layer, .opacity, to: 0) { finished in
                XCTAssertTrue(finished)
                XCTAssertEqual(layer.presentation.positionX, 1)
                events.append("second")
            }
        }
        XCTAssertEqual(events, ["render 1.0", "first", "second", "render 2.0", "observer", "render 3.0"])
        XCTAssertEqual(layer.model.positionX, 3)
    }

    func testRemovalDuringCompletionRejectsEarlierQueuedWriteBeforeCancellation() {
        let timeline = LoomAnimationTimeline()
        let old = timeline.makeLayer()
        let trigger = timeline.makeLayer()
        var events: [String] = []
        timeline.commit(at: 0) {
            $0.set(old, .positionY, to: 5, timing: linear) { finished in
                XCTAssertFalse(finished)
                events.append("cancelled")
            }
        }
        timeline.commit(at: 0) {
            $0.set(trigger, .positionX, to: 1) { _ in
                timeline.commit(at: 1) {
                    events.append("built")
                    $0.set(old, .positionY, to: 9) { finished in
                        XCTAssertFalse(finished)
                        events.append("rejected")
                    }
                }
                timeline.remove(old)
                XCTAssertFalse(old.isAttached)
                XCTAssertFalse(timeline.hasAnimations)
                events.append("removed")
            }
            $0.set(trigger, .positionY, to: 1) { _ in events.append("sibling") }
        }
        XCTAssertEqual(events, ["built", "removed", "sibling", "rejected", "cancelled"])
        XCTAssertEqual(old.model.positionY, 5)
        XCTAssertEqual(old.presentation.positionY, 0)
    }

    func testRetargetCancellationCannotAdvanceThroughReplacementCompletionGroup() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer()
        var events: [String] = []
        timeline.commit(at: 0) {
            $0.set(layer, .positionX, to: 10, timing: linear) { finished in
                XCTAssertFalse(finished)
                events.append("interrupted")
                timeline.advance(to: 1.5)
            }
        }
        timeline.commit(at: 0.5) {
            $0.set(layer, .positionX, to: 20, timing: linear) { finished in
                XCTAssertTrue(finished)
                events.append("finished")
            }
            $0.set(layer, .opacity, to: 1) { _ in
                XCTAssertEqual(layer.model.positionX, 20)
                XCTAssertEqual(layer.presentation.positionX, 5)
                events.append("unchanged")
            }
        }
        XCTAssertEqual(events, ["interrupted", "unchanged", "finished"])
        XCTAssertEqual(layer.presentation.positionX, 20)
        XCTAssertFalse(timeline.hasAnimations)
    }

    func testInvalidAndUnchangedFollowUpsDoNotNestCallbacks() {
        let timeline = LoomAnimationTimeline()
        let layer = timeline.makeLayer()
        var depth = 0
        var peak = 0
        var calls = 0
        func submit(_ index: Int) {
            let valid = index.isMultiple(of: 2)
            timeline.commit(at: valid ? 0 : .nan) {
                $0.set(layer, .opacity, to: 1) { finished in
                    XCTAssertEqual(finished, valid)
                    depth += 1
                    peak = max(peak, depth)
                    calls += 1
                    if index < 10_000 && depth < 32 { submit(index + 1) }
                    depth -= 1
                }
            }
        }
        submit(0)
        XCTAssertEqual(peak, 1)
        XCTAssertEqual(calls, 10_001)
    }

    func testConsumedObserverTransactionReleasesCapturesBeforeNextRender() {
        final class Owner {}
        weak var owner: Owner?
        var timeline: LoomAnimationTimeline!
        timeline = LoomAnimationTimeline { updates in
            guard let update = updates.first else { return }
            if update.value == 1 {
                let capture = Owner()
                owner = capture
                timeline.commit(at: 1) {
                    $0.set(update.layer, .positionX, to: 2) { _ in XCTAssertTrue(owner === capture) }
                }
                timeline.commit(at: 2) { $0.set(update.layer, .positionX, to: 3) }
            } else if update.value == 3 {
                XCTAssertNil(owner)
            }
        }
        defer { timeline = nil }
        let layer = timeline.makeLayer()
        timeline.commit(at: 0) { $0.set(layer, .positionX, to: 1) }
        XCTAssertEqual(layer.presentation.positionX, 3)
    }
}
