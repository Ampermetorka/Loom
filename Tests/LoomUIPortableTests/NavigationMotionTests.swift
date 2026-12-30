import LoomCore
import LoomNavigation
@testable import LoomUI
import XCTest

final class NavigationMotionTests: XCTestCase {
    private func transition(_ style: ViewControllerStyle, attached: Bool = true, swiping: Bool = false, leaves: Bool = false, keepLeft: CGFloat = 0) -> NavigationTransition {
        NavigationTransition(style, attached: attached, swiping: swiping, leavesStack: leaves, keepLeft: keepLeft)
    }

    func testAScreenWithoutAWindowChangesAtOnce() {
        XCTAssertEqual(transition(.push).style, .push)
        XCTAssertEqual(transition(.pop).style, .pop)
        XCTAssertTrue(transition(.pop).animated)
        XCTAssertEqual(transition(.push, attached: false).style, .none)
        XCTAssertFalse(transition(.push, attached: false).animated)
        XCTAssertFalse(transition(.none).animated)
    }

    private final class Stage: NavigationSwipeStage {
        var pageIsMoving = false
        var isCovered = false
        var pointerIsClaimed = false
        var canGoBack = true
        var hasOpenSwipe = false
        var log: [String] = []
        var onUnlock: () -> Void = {}

        func announce(_ swipe: LoomSwipeTracker) { log.append("announce \(swipe.phase) \(Int(swipe.distance))") }
        func begin() { log.append("begin") }
        func track(_ distance: CGFloat) -> CGFloat { log.append("track \(Int(distance))"); return distance / 2 }
        func unlock() { log.append("unlock"); onUnlock() }
        func goBack() { log.append("back") }
        func abort() { log.append("abort") }
        func settle(animated: Bool) { log.append("settle \(animated)") }
    }

    private func dragged(_ distance: CGFloat) -> LoomSwipeTracker {
        var swipe = LoomSwipeTracker(fingerDelta: 5, at: 0)
        swipe.track(fingerDelta: 0, at: 0.01)
        swipe.track(fingerDelta: distance, at: 0.02)
        return swipe
    }

    func testASwipeStartsOnlyOnAnIdleUncoveredPage() {
        for block in [\Stage.pageIsMoving, \Stage.isCovered, \Stage.pointerIsClaimed] {
            let stage = Stage()
            stage[keyPath: block] = true
            var swipe = LoomSwipeTracker(fingerDelta: 5, at: 0)
            XCTAssertFalse(swipe.navigate(stage, animated: true))
            XCTAssertEqual(stage.log, [])
        }
        let stage = Stage()
        var forward = LoomSwipeTracker(fingerDelta: -5, at: 0)
        XCTAssertFalse(forward.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, [])
        var swipe = LoomSwipeTracker(fingerDelta: 5, at: 0)
        XCTAssertTrue(swipe.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, ["announce began 0", "begin"])
        stage.log = []
        stage.canGoBack = false
        XCTAssertFalse(swipe.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, ["announce began 0"])
    }

    func testAMovingSwipeStopsWhereThePageStops() {
        let stage = Stage()
        stage.isCovered = true
        stage.pageIsMoving = true
        var swipe = dragged(80)
        XCTAssertFalse(swipe.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, ["announce changed 80", "track 80"])
        XCTAssertEqual(swipe.distance, 40)
    }

    func testACompletedSwipeGoesBackUnlessSomethingCoversThePage() {
        let stage = Stage()
        var swipe = dragged(300).ending(width: 800, at: 1, cancelled: false, flings: false)
        XCTAssertFalse(swipe.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, ["announce committed 300", "unlock", "back"])
        stage.log = []
        stage.hasOpenSwipe = true
        stage.onUnlock = { stage.isCovered = true }
        XCTAssertFalse(swipe.navigate(stage, animated: true))
        XCTAssertEqual(stage.log, ["announce committed 300", "unlock", "abort"])
    }

    func testACancelledSwipeReturns() {
        let stage = Stage()
        var swipe = dragged(30).ending(width: 800, at: 1, cancelled: false, flings: false)
        XCTAssertFalse(swipe.navigate(stage, animated: false))
        XCTAssertEqual(stage.log, ["announce cancelled 30", "settle false"])
    }

    func testKeysOfAMainAndAnEmbeddedStack() {
        XCTAssertEqual(NavigationKey.commandBack.rawValue, 33)
        XCTAssertEqual(NavigationKey.plain(inMainStack: true).map(\.rawValue), [53, 36, 123, 124, LoomKeyNames.pointerBack])
        XCTAssertEqual(NavigationKey.plain(inMainStack: false).map(\.rawValue), [53, LoomKeyNames.pointerBack])
        XCTAssertEqual(NavigationKey.escape.priority(inMainStack: true, own: .low), .medium)
        XCTAssertEqual(NavigationKey.escape.priority(inMainStack: false, own: .low), .low)
        XCTAssertEqual(NavigationKey.submit.priority(inMainStack: true, own: .low), .low)
        XCTAssertLessThan(HandlerPriority.low, .medium)
    }

    func testABackKeyGoesBackWhenTheScreenRejectsIt() {
        func press(locked: Bool = false, covered: Bool = false, depth: Int = 2, _ answer: KeyHandlerResult) -> (KeyHandlerResult, String) {
            var log = ""
            let result = NavigationKeyRoute(locked: locked, covered: covered, depth: depth).back({ log += "screen "; return answer }, goBack: { log += "back" })
            return (result, log)
        }
        XCTAssertTrue(press(.rejected) == (.invoked, "screen back"))
        XCTAssertTrue(press(depth: 1, .rejected) == (.rejected, "screen back"))
        XCTAssertTrue(press(.invoked) == (.invoked, "screen "))
        XCTAssertTrue(press(.invokeNext) == (.invokeNext, "screen "))
        XCTAssertTrue(press(locked: true, covered: true, .rejected) == (.invoked, ""))
        XCTAssertTrue(press(covered: true, .rejected) == (.invokeNext, ""))
    }

    func testTheNextKeyAndEmbeddedStacks() {
        XCTAssertEqual(NavigationKeyRoute(locked: false, covered: false, depth: 1).next { .rejected }, .rejected)
        XCTAssertEqual(NavigationKeyRoute(locked: true, covered: false, depth: 1).next { .rejected }, .invoked)
        XCTAssertEqual(NavigationKeyRoute(locked: false, covered: true, depth: 1).next { .rejected }, .invokeNext)
        var steps = 0
        XCTAssertEqual(NavigationKeyRoute.embedded(.rejected, depth: 2) { steps += 1 }, .invoked)
        XCTAssertEqual(steps, 1)
        XCTAssertEqual(NavigationKeyRoute.embedded(.rejected, depth: 1) { steps += 1 }, .rejected)
        XCTAssertEqual(NavigationKeyRoute.embedded(.invokeNext, depth: 2) { steps += 1 }, .invokeNext)
        XCTAssertEqual(steps, 1)
    }
}
