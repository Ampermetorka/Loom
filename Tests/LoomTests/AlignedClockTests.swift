import LoomCompiler
@testable import LoomCore
import XCTest

final class AlignedClockTests: XCTestCase {
    private final class Host: LoomRuntimeDelegate {
        var times: [Double] = []
        let done: XCTestExpectation

        init(_ done: XCTestExpectation) { self.done = done }

        func loomRuntimeNeedsFlush(_ runtime: LoomRustSession) {}

        func loomRuntime(_ runtime: LoomRustSession, emitted name: String, args: [Value]) {
            times += args.compactMap(\.asDouble)
            if times.count == 5 { done.fulfill() }
        }
    }

    func testRealTimersTickOncePerMultipleAndAreReleased() throws {
        let document = try LoomCompiler.compile("import time\nimport format\nstate now = 0 from time.now(250)\non change(name) { emit(\"tick\", now, format.dateTime(now)) }\nText(\"\\(now)\")", trust: .untrusted)
        let settled = expectation(description: "settled"), host = Host(expectation(description: "ticks"))
        var runtime: LoomRustSession? = LoomRustSession(document: document, libraries: .standard, trust: .untrusted)
        runtime?.delegate = host
        runtime?.activateSources()
        #if DEBUG
        let asked = LoomFormatters.questions
        #endif
        wait(for: [host.done], timeout: 10)
        #if DEBUG
        XCTAssertEqual(LoomFormatters.questions, asked)
        #endif
        let multiples = host.times.map { ($0 / 0.25).rounded(.down) }
        XCTAssertEqual(multiples, Array(Set(multiples)).sorted())
        XCTAssertTrue(host.times.dropFirst().allSatisfy { $0 / 0.25 - ($0 / 0.25).rounded(.down) < 0.5 }, "\(host.times)")
        runtime?.stopSources()
        XCTAssertEqual(runtime?.due, .infinity)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { settled.fulfill() }
        wait(for: [settled], timeout: 10)
        XCTAssertEqual(host.times.count, 5)
        runtime?.activateSources()
        XCTAssertEqual(host.times.count, 6)
        weak let gone = runtime
        runtime = nil
        XCTAssertNil(gone)
    }
}
