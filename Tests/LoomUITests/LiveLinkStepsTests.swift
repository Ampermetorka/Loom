import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

@MainActor final class LiveLinkStepsTests: XCTestCase {
    private struct Frame {
        var timestamp: Double
        var target: Double
        var refresh = 0.00625
    }

    private let frames = LoomScreenFrames.shared
    private var host = 0.0
    private var log: [Frame] = []
    private var saved: (Bool, () -> Bool, Bool, () -> CFTimeInterval) = (false, { false }, true, CACurrentMediaTime)

    override func setUp() async throws {
        saved = (LoomMetalGlass.enabled, LoomMetalGlass.reduceTransparency, frames.isForeground, frames.hostTime)
        LoomMetalGlass.enabled = true
        LoomMetalGlass.reduceTransparency = { false }
        frames.isForeground = false
        frames.hostTime = { [unowned self] in self.host }
        log = []
    }

    override func tearDown() async throws {
        LoomMetalGlass.enabled = saved.0
        LoomMetalGlass.reduceTransparency = saved.1
        frames.hostTime = saved.3
        frames.isForeground = saved.2
    }

    private func recorded() throws -> [Frame] {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Fixtures/display-link-160hz.json")
        return try JSONDecoder().decode([[Double]].self, from: Data(contentsOf: url)).map { Frame(timestamp: $0[0], target: $0[1]) }
    }

    private func synthetic(from start: Double, rate: Double, count: Int, refresh: Double? = nil) -> [Frame] {
        let first = (start * 24e6).rounded()
        return (0..<count).map { i in
            let t = (first + (Double(i) * 24e6 / rate).rounded()) * (1 / 24e6)
            return Frame(timestamp: t, target: t + 1 / rate, refresh: refresh ?? 1 / rate)
        }
    }

    private func deliver(_ f: Frame) {
        host = f.timestamp + 0.00005
        log.append(f)
        frames.deliver(timestamp: f.timestamp, target: f.target, refresh: f.refresh)
    }

    private func steps(_ spring: MetalGlassSpring, remaining: Double) -> Int? {
        var sample = MetalGlassSpringValue(1)
        sample.retarget(0, spring: spring, at: 0)
        let misses = (0..<400).map { n in (n, abs(abs(sample.displacement(tau: (Double(n) + 0.5) / 300)) - remaining)) }.sorted { $0.1 < $1.1 }
        return misses[0].1 < 0.05 * misses[1].1 ? misses[0].0 : nil
    }

    private func score(_ observed: [(Frame, Double)], start: Frame, spring: MetalGlassSpring, line: UInt = #line) throws {
        var counted = 0
        for (f, remaining) in observed where f.target > start.target && remaining > 1e-4 {
            let link = (f.timestamp - start.timestamp) * 300
            let got = try XCTUnwrap(steps(spring, remaining: remaining), "no step gives \(remaining)", line: line)
            counted += 1
            XCTAssertEqual(got, Int(link.rounded(.down)), "at +\(link) steps", line: line)
        }
        XCTAssertGreaterThan(counted, 20, line: line)
    }

    private func mount(_ source: String) throws -> (LoomView, NSWindow) {
        guard LoomShaders.isAvailable, #available(macOS 10.14, *), LoomMetalGlassPipelines.shared != nil else { throw XCTSkip("Metal glass pipelines unavailable") }
        let view = try loomView(source, width: 420, height: 160)
        let window = makeWindow(view)
        view.updateNow()
        return (view, window)
    }

    func testInteractivePressStepsOnTheDisplayedFrames() throws {
        let recording = try recorded()
        for idle in [false, true] {
            let (view, window) = try mount("""
            ZStack(alignment: .topLeading) {
                Rect().fill("#808080").frame(width: 420, height: 160)
                ZStack {}.frame(width: 200, height: 60).glass(radius: 30, interactive: true).onTap {}.offset(x: 100, y: 50).id("press")
            }.frame(width: 420, height: 160)
            """)
            defer { window.close() }
            let l = try XCTUnwrap(view.mountedLayer("press"))
            let m = try XCTUnwrap(l.surface?.metalGlass)
            if idle {
                synthetic(from: recording[8].timestamp - 9.0017, rate: 160, count: 4).forEach(deliver)
                host = recording[9].timestamp - 0.004
            } else {
                recording[0...8].forEach(deliver)
                host = recording[8].timestamp + 0.003
            }
            view.renderer.metalPress(l, local: CGPoint(x: 100, y: 30), tracking: true)
            let spring = MetalGlassSpring.flex(width: 200), depth = 2.25 / 200
            var sample = MetalGlassSpringValue(-depth)
            sample.retarget(0, spring: spring, at: 0)
            var checked = 0
            for i in 9...70 {
                deliver(recording[i])
                view.renderer.tickMetalPress(m, layer: l)
                let shown = recording[i + 1]
                guard shown.target > recording[11].target, let st = m.pressState else { continue }
                let n = Int(((shown.target - recording[10].target) * 300 + 0.001).rounded(.down)) + 10
                let expected = 1 + depth + sample.displacement(tau: (Double(n) + 0.5) / 300)
                guard abs(st.scale - 1 - depth) > depth * 0.02 else { continue }
                XCTAssertEqual(st.scale, expected, accuracy: 1e-9, "idle \(idle) frame \(i)")
                checked += 1
            }
            XCTAssertGreaterThan(checked, 15)
        }
    }

    func testTheLensBehindPlainControlsCountsLinkSteps() throws {
        let recording = try recorded()
        for idle in [false, true] {
            let host = CALayer()
            let lens = LoomMetalLens(in: host)
            defer { lens.remove() }
            if idle {
                synthetic(from: recording[8].timestamp - 9.0017, rate: 160, count: 4).forEach(deliver)
                self.host = recording[9].timestamp - 0.004
            } else {
                recording[0...8].forEach(deliver)
                self.host = recording[8].timestamp + 0.003
            }
            let frame = CGRect(x: 10, y: 10, width: 60, height: 30)
            lens.update(frame: frame, progress: 0, scale: 2, animation: .immediate)
            lens.update(frame: frame, progress: 1, scale: 2, animation: .spring(duration: 0.3))
            var seen: [(Frame, Double)] = []
            for f in recording[9...150] {
                deliver(f)
                seen.append((f, 1 - Double(lens.progress)))
            }
            try score(seen, start: recording[9], spring: .lift)
        }
    }

    func testTheTimerFallbackKeepsTheFixedLatencies() throws {
        let recording = try recorded()
        let (_, window) = try mount("Rect().frame(width: 420, height: 160)")
        defer { window.close() }
        let lens = LoomMetalLens(in: CALayer())
        defer { lens.remove() }
        recording[0...8].forEach(deliver)
        host = recording[8].timestamp + 0.01
        frames.timerStep()
        XCTAssertNil(frames.frameGrid)
        XCTAssertEqual(frames.modelTime, host)
        let down = host
        lens.update(frame: CGRect(x: 0, y: 0, width: 60, height: 30), progress: 0, scale: 2, animation: .immediate)
        lens.update(frame: CGRect(x: 0, y: 0, width: 60, height: 30), progress: 1, scale: 2, animation: .spring(duration: 0.3))
        var last: CGFloat = 0
        for i in 1...60 {
            host = down + Double(i) / 60
            frames.timerStep()
            XCTAssertGreaterThanOrEqual(lens.progress, last)
            last = lens.progress
        }
        XCTAssertEqual(last, 1, accuracy: 1e-3)
    }

    func testARepeatedOrEarlierTargetReplacesTheHistoryAndItStaysBounded() {
        var grid = MetalGlassSegmentedLens.FrameGrid(origin: 1, period: 0.01)
        grid.noteFrame(target: 1.03, timestamp: 1, period: 0.01)
        grid.noteFrame(target: 1.03, timestamp: 1.02, period: 0.01)
        XCTAssertEqual(grid.linkTimes, [1.02])
        grid.noteFrame(target: 1.02, timestamp: 1.01, period: 0.01)
        XCTAssertEqual(grid.known, [1.02])
        for i in 0..<2000 { grid.noteFrame(target: 2 + Double(i) * 0.01, timestamp: 1.99 + Double(i) * 0.01, period: 0.01) }
        XCTAssertEqual(grid.known.count, 512)
        XCTAssertEqual(grid.linkTimes.count, 512)
    }
}
