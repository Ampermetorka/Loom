import Foundation
import HostInput
import PlatformServices
import XCTest

#if LOOM_PLATFORM_SERVICES
final class HostObserversTests: XCTestCase {
    func testAnEventReachesEveryObserverUntilItIsCancelled() {
        var steps: [String] = []
        let observers = HostEventObservers<Int>(start: { steps.append("start") }, stop: { steps.append("stop") })
        let first = observers.add { steps.append("first \($0)") }
        let second = observers.add { steps.append("second \($0)") }
        XCTAssertEqual(observers.count, 2)
        observers.notify(1)
        first.cancel()
        observers.notify(2)
        second.cancel()
        XCTAssertEqual(observers.count, 0)
        XCTAssertEqual(steps.first, "start")
        XCTAssertEqual(steps.dropFirst(), ["first 1", "second 1", "second 2", "stop"])
        observers.add { _ in }.cancel()
        XCTAssertEqual(Array(steps.dropFirst(5)), ["start", "stop"])
    }

    func testReleasingAnObserverCanCancelAnotherObserver() {
        var steps: [String] = []
        let observers = HostObservers(start: { steps.append("start") }, stop: { steps.append("stop") })
        let outer = {
            let inner = observers.add {}
            return observers.add { withExtendedLifetime(inner) {} }
        }()
        outer.cancel()
        XCTAssertEqual(observers.count, 0)
        XCTAssertEqual(steps, ["start", "stop"])
    }

    func testAnObserverCancelledDuringAnEventIsSkipped() {
        let observers = HostObservers()
        var kept: [PlatformObservation] = [], seen = 0
        kept = (0..<2).map { _ in observers.add { seen += 1; kept.forEach { $0.cancel() } } }
        observers.notify()
        XCTAssertEqual(seen, 1)
    }

    func testWaitingRepliesAreHandedOverOnce() {
        let replies = HostReplies<Int?>()
        var answers: [Int?] = []
        let first = replies.add { answers.append($0) }
        _ = replies.add { answers.append($0) }
        replies.answer(first, 7)
        let waiting = replies.removeAll()
        XCTAssertEqual(waiting.count, 1)
        waiting.forEach { $0(nil) }
        replies.answer(first, 8)
        XCTAssertTrue(replies.removeAll().isEmpty)
        XCTAssertEqual(answers, [7, nil])
    }
}
#endif
