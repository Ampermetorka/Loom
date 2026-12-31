import LoomCompiler
@testable import LoomCore
import XCTest

final class GeometryPublishingTests: XCTestCase {
    private func make(_ source: String) throws -> (LoomRustSession, () -> Void) {
        let runtime = LoomRustSession(document: try LoomCompiler.compile(source))
        let engine = LoomHostLayout(measurer: FixedMeasurer())
        let layout = {
            _ = runtime.flush()
            engine.placePage(runtime, in: CGSize(width: 100, height: 60))
        }
        layout()
        return (runtime, layout)
    }

    private func field(_ runtime: LoomRustSession, _ state: String, _ name: String) -> Double? {
        guard case let .record(record)? = runtime.value(of: state) else { return nil }
        return record[name]?.asDouble
    }

    private func publish(_ steps: [(width: Int, feedback: LoomGeometryFeedback, publishes: Bool, seen: Double)]) throws {
        let (runtime, layout) = try make("""
        state box = null
        state width = 50
        VStack { Rect().frame(width: width, height: 10).geometry($box) }
        """)
        for step in steps {
            runtime.set("width", .int(step.width))
            layout()
            XCTAssertEqual(runtime.publishGeometry(feedback: step.feedback), step.publishes)
            XCTAssertEqual(field(runtime, "box", "width"), step.seen)
        }
    }

    func testAReturnToThePreviousFrameWaitsForTheHoldTime() throws {
        let at = { LoomGeometryFeedback.heldFor(seconds: 0.25, now: $0) }
        try publish([(50, at(1), true, 50), (80, at(1.1), true, 80), (50, at(1.2), false, 80), (50, at(1.4), true, 50)])
    }

    func testAReturnToThePreviousFrameWaitsUntilTheLayoutSettles() throws {
        let held = LoomGeometryFeedback.heldUntilSettled
        try publish([(50, held, true, 50), (80, held, true, 80), (50, held, false, 80), (80, held, false, 80), (50, held, true, 50)])
    }
}
