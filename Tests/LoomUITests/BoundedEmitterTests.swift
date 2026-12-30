import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

/// The particles of a page under an add-on's effect budget, as Core Animation is left to emit them: one test for each limit.
final class BoundedEmitterTests: XCTestCase {
    private let source = """
    state shown = true
    on go() { }
    ZStack {
        if shown {
            Particles(birthRate: 2000, lifetime: 6, lifetimeRange: 4, velocity: 80, duration: 5).frame(width: 100, height: 100)
        }
    }
    """

    private func render(_ source: String, budget: LoomEffectBudget?, trust: LoomTrust = .user) throws -> (LoomView, NSWindow) {
        let doc = try Document(data: LoomCompiler.compile(source).encoded())
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 300), trust: trust, rendersInitially: false)
        view.effectBudget = budget
        let window = makeWindow(view, style: [.titled])
        view.updateNow()
        return (view, window)
    }

    private func emitter(_ view: LoomView) throws -> CAEmitterLayer {
        func find(_ layer: CALayer) -> [CAEmitterLayer] { ((layer as? CAEmitterLayer).map { [$0] } ?? []) + (layer.sublayers ?? []).flatMap(find) }
        view.rustPage?.flushPendingSync()
        let found = find(try XCTUnwrap(view.layer))
        XCTAssertEqual(found.count, 1)
        return try XCTUnwrap(found.first)
    }

    func testABudgetedBurstLastsHalfASecondAtMost() throws {
        let (view, window) = try render(source, budget: .plugin)
        let fx = try emitter(view)
        XCTAssertEqual(fx.birthRate, 0, "the emitter rests after its burst")
        XCTAssertEqual(try XCTUnwrap(fx.animation(forKey: LoomPipelineHost.burstKey)).duration, 0.5, accuracy: 0.001)
        _ = window
    }

    func testABudgetedBurstHoldsThreeHundredParticlesAtMost() throws {
        let (view, window) = try render(source, budget: .plugin)
        let emitted = try XCTUnwrap(emitter(view).emitterCells).reduce(Float(0)) { $0 + $1.birthRate * 0.5 }
        XCTAssertLessThanOrEqual(emitted, 300.5)
        XCTAssertGreaterThan(emitted, 200, "the limit is what cuts the burst down")
        _ = window
    }

    func testABudgetedParticleLivesTwoSecondsAtMost() throws {
        let (view, window) = try render(source, budget: .plugin)
        for cell in try XCTUnwrap(emitter(view).emitterCells) { XCTAssertLessThanOrEqual(cell.lifetime + cell.lifetimeRange, 2.001) }
        _ = window
    }

    func testABudgetedViewGetsFourBurstsForAUserAction() throws {
        let (view, window) = try render(source, budget: .plugin)
        func again() throws -> CAEmitterLayer {
            set(view, "shown", .bool(false))
            set(view, "shown", .bool(true))
            return try emitter(view)
        }
        XCTAssertNotNil(try emitter(view).animation(forKey: LoomPipelineHost.burstKey), "the first")
        for burst in 2...4 { XCTAssertNotNil(try again().animation(forKey: LoomPipelineHost.burstKey), "burst \(burst)") }
        let refused = try again()
        XCTAssertNil(refused.animation(forKey: LoomPipelineHost.burstKey), "a timer can't keep an emitter going")
        XCTAssertEqual(refused.birthRate, 0)
        XCTAssertTrue(view.handle("go", directInput: true))
        XCTAssertNotNil(try again().animation(forKey: LoomPipelineHost.burstKey), "a click or key fires the next burst")
        _ = window
    }

    func testABudgetTakenFromAnOpenPageFreesItsParticlesAtOnce() throws {
        let (view, window) = try render("Particles(image: \"star\", birthRate: 20, lifetime: 1).frame(width: 40, height: 40)", budget: .plugin, trust: .app)
        XCTAssertEqual(try emitter(view).birthRate, 0)
        view.effectBudget = nil
        view.updateNow()
        let free = try emitter(view)
        XCTAssertEqual(free.birthRate, 1)
        XCTAssertNil(free.animation(forKey: LoomPipelineHost.burstKey))
        _ = window
    }
}
