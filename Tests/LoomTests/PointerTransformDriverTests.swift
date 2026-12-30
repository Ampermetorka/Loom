import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

private final class PoseLayer {
    let name: String
    var size = CGSize(width: 100, height: 64)

    init(_ name: String) {
        self.name = name
    }
}

private final class PoseInput: LoomInputHost {
    final class Monitor: LoomEventMonitor {
        private(set) var isCancelled = false
        func cancel() { isCancelled = true }
    }

    let accessibility = Monitor()
    var accessibilityChanged: (() -> Void)?
    var modifiers: LoomModifierFlags = []
    var isActive = true
    var reducesMotion = false
    var reducesTransparency = false

    func onAccessibilityChange(_ action: @escaping () -> Void) -> LoomEventMonitor {
        accessibilityChanged = action
        return accessibility
    }

    func hasModal(over window: LoomHostWindow) -> Bool { false }
    func capturePointer(in window: LoomHostWindow, lost: @escaping () -> Void) -> LoomEventMonitor { Monitor() }
    func onDeactivation(_ action: @escaping () -> Void) -> LoomEventMonitor { Monitor() }
    func monitor(_ kinds: Set<LoomEventKind>, _ consumes: @escaping (LoomInputEvent) -> Bool) -> LoomEventMonitor { Monitor() }
}

private final class PoseSurface: LoomPointerTransformHost {
    let accessible = PoseInput()
    var reducesMotion: Bool { accessible.reducesMotion }
    var isAttached = true
    var framePeriod = 0.0
    var tick: ((Double) -> Void)?
    var commits: [Bool] = []
    var applied: [String] = []
    var poseChanges = 0
    var shaderWrites: [SIMD4<Float>] = []

    func onAccessibilityChange(_ action: @escaping () -> Void) -> LoomEventMonitor? {
        accessible.onAccessibilityChange(action)
    }

    func startFrames(_ tick: @escaping (Double) -> Void) -> () -> Void {
        self.tick = tick
        return { [weak self] in self?.tick = nil }
    }

    func commit(disablingActions: Bool, _ changes: () -> Void) {
        commits.append(disablingActions)
        changes()
    }

    func contentPoint(_ point: CGPoint, in element: Element) -> CGPoint? {
        var local = point
        var ancestor: Element? = element
        while let current = ancestor {
            local.x -= current.frame.minX
            local.y -= current.frame.minY
            ancestor = current.parent
        }
        return local
    }

    func metrics(of layer: PoseLayer) -> (size: CGSize, scale: CGFloat) {
        (size: layer.size, scale: 2)
    }

    func apply(_ binding: LoomPointerTransformBinding<PoseLayer>, throttled: Bool) {
        applied.append((binding.layer?.name ?? "") + (throttled ? " frame" : ""))
        if let written = binding.writeShader(throttled: throttled) { shaderWrites.append(written.value) }
    }

    func posesChanged() {
        poseChanges += 1
    }
}

final class PointerTransformDriverTests: XCTestCase {
    private typealias Driver = LoomPointerTransformDriver<PoseSurface>

    private let center = CGPoint(x: 60, y: 42)
    private let corner = CGPoint(x: 85, y: 58)
    private var session: LoomLayoutSession!
    private var surface: PoseSurface!
    private var driver: Driver!
    private var layers: [PoseLayer] = []

    override func setUpWithError() throws {
        session = LoomLayoutSession(document: try LoomCompiler.compile("""
        state off = false
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 100, height: 64).id("face")
                Rect().frame(width: 20, height: 20).id("title")
            }.frame(width: 100, height: 64).disabled(off).id("tile")
        }.padding(10)
        """), measurer: FixedMeasurer())
        _ = session.layout(in: CGSize(width: 200, height: 200))
        surface = PoseSurface()
        driver = Driver(host: surface, frozen: false)
    }

    private func element(_ id: String) throws -> Element {
        func find(_ e: Element) -> Element? {
            e.style.id == id ? e : e.children.lazy.compactMap(find).first
        }
        return try XCTUnwrap(find(session.runtime.root))
    }

    @discardableResult
    private func bind(_ layer: PoseLayer, _ specification: Value, colors: [LoomColor] = [],
                      _ controls: LoomPointerTransformControls = LoomPointerTransformControls()) throws -> Driver.Binding {
        let reference = try XCTUnwrap(LoomPointerTransformSpec.reference(in: specification, from: element(layer.name)))
        let binding = Driver.Binding(layer: layer, reference: reference, specification: specification, colors: colors)
        layers.append(layer)
        driver.bind(binding, controls, to: layer)
        return binding
    }

    private func runFrames(limit: Int = 200) -> Int {
        var frames = 0
        while let tick = surface.tick, frames < limit {
            tick(1.0 / 60)
            frames += 1
        }
        return frames
    }

    func testAShaderGetsThePoseAtItsOwnRateAndExactlyAtRest() throws {
        let face = PoseLayer("face"), slow = PoseLayer("title")
        let every = try bind(face, ["reference": "tile", "shaderArgument": 2])
        XCTAssertEqual(every.shaderValue, .zero)
        driver.move(to: corner)
        XCTAssertEqual(surface.shaderWrites.count, 1)
        let frames = runFrames()
        XCTAssertEqual(surface.shaderWrites.count, frames + 1)
        XCTAssertEqual(every.shaderValue, SIMD4(0.5, 0.5, 1, 0))
        driver.move(to: nil)
        _ = runFrames()
        let capped = try bind(slow, ["reference": "tile", "shaderArgument": 0, "shaderFps": 20])
        driver.remove(face)
        surface.shaderWrites = []
        driver.move(to: corner)
        let all = runFrames()
        XCTAssertGreaterThan(all, 20)
        XCTAssertLessThan(surface.shaderWrites.count, all / 2)
        XCTAssertEqual(capped.shaderValue, capped.argument)
        XCTAssertEqual(capped.argument, SIMD4(0.5, 0.5, 1, 0))
        driver.setRoll(0.25, reference: "tile")
        XCTAssertEqual(capped.shaderValue?.w, 0.25)
        driver.reset()
        XCTAssertEqual(capped.shaderValue, SIMD4(0, 0, 0, 0.25))
    }

    func testAFrameLastsAsLongAsItsTickThenThePeriodAndNeverOverATenthOfASecond() throws {
        let frames: [(dt: Double, period: Double, x: Double, hover: Double)] = [
            (1.0 / 60, 1.0 / 30, 0.1, 0.1), (0, 1.0 / 30, 0.18, 0.19), (0, 0, 0.1, 0.1), (5, 0, 0.368928, 0.468559)
        ]
        for (dt, period, x, hover) in frames {
            driver = Driver(host: surface, frozen: false)
            surface.framePeriod = period
            let binding = try bind(PoseLayer("face"), ["reference": "tile", "returnSpring": 0])
            driver.move(to: corner)
            surface.tick?(dt)
            XCTAssertEqual(binding.state.pose.x, x, accuracy: 1e-9, "tick \(dt) period \(period)")
            XCTAssertEqual(binding.state.pose.z, hover, accuracy: 1e-9, "tick \(dt) period \(period)")
        }
    }

    func testARollAppliesAtOnceAtRestAndWaitsForTheNextFrameInMotion() throws {
        let binding = try bind(PoseLayer("face"), ["reference": "tile", "yaw": 6, "returnSpring": 0])
        surface.applied = []
        driver.setRoll(0.2, reference: "tile")
        driver.setRoll(0.2, reference: "tile")
        driver.setRoll(0.9, reference: "elsewhere")
        XCTAssertEqual(surface.applied, ["face"])
        XCTAssertEqual(surface.commits, [true])
        XCTAssertEqual(surface.poseChanges, 1)
        XCTAssertEqual(try XCTUnwrap(binding.transform).m11, cos(0.2), accuracy: 1e-12)

        driver.move(to: center)
        driver.setRoll(0.4, reference: "tile")
        XCTAssertEqual(surface.commits, [true])
        XCTAssertEqual(try XCTUnwrap(binding.transform).m11, cos(0.2), accuracy: 1e-12)
        surface.tick?(1.0 / 60)
        XCTAssertEqual(surface.applied, ["face", "face frame"])
        XCTAssertEqual(try XCTUnwrap(binding.transform).m11, cos(0.4), accuracy: 1e-12)

        driver.update(binding, LoomPointerTransformControls(roll: 0.1))
        driver.setFrozen(true)
        XCTAssertNil(surface.tick)
        XCTAssertEqual(surface.applied, ["face", "face frame", "face"])
        XCTAssertEqual(surface.poseChanges, 3)
        XCTAssertEqual(try XCTUnwrap(binding.transform).m11, cos(0.5), accuracy: 1e-12)
    }

    func testSuspendedAndDisabledReferencesRest() throws {
        let binding = try bind(PoseLayer("face"), ["reference": "tile", "returnSpring": 0])
        driver.move(to: corner)
        driver.update(binding, LoomPointerTransformControls(suspended: true))
        XCTAssertEqual(binding.state.target, .zero)
        driver.move(to: center)
        XCTAssertEqual(binding.state.target, .zero)
        driver.update(binding, LoomPointerTransformControls())
        XCTAssertEqual(binding.state.target, SIMD3(0, 0, 1))

        session.runtime.set("off", .bool(true))
        _ = session.layout(in: CGSize(width: 200, height: 200))
        driver.move(to: corner)
        XCTAssertEqual(binding.state.target, .zero)
    }

    func testFramesEndWithTheLastLayerTheHostOrTheDriver() throws {
        let face = PoseLayer("face"), title = PoseLayer("title")
        try bind(face, ["reference": "tile"])
        try bind(title, ["reference": "tile"])
        driver.move(to: corner)
        driver.remove(face)
        XCTAssertFalse(driver.isEmpty)
        XCTAssertNotNil(surface.tick)
        driver.remove(title)
        XCTAssertTrue(driver.isEmpty)
        XCTAssertNil(surface.tick)

        try bind(face, ["reference": "tile"])
        XCTAssertNotNil(surface.tick)
        surface.isAttached = false
        surface.tick?(1.0 / 60)
        XCTAssertNil(surface.tick)
        driver.move(to: corner)
        XCTAssertNil(surface.tick)

        surface.isAttached = true
        driver.move(to: corner)
        XCTAssertNotNil(surface.tick)
        driver = nil
        XCTAssertNil(surface.tick)
        XCTAssertTrue(surface.accessible.accessibility.isCancelled)
    }
}
