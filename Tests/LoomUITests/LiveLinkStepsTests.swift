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
    private let flexSteps = [
        0.6014863622186466, 0.5173145917749555, 0.43544884684193624, 0.35762541355394273, 0.2851418872718556, 0.21890636904084937,
        0.15948763053549123, 0.13243175113388897, 0.08368403216080808, 0.04201147942347474, 0.007172116011974733, -0.021211517064112333,
        -0.043616480775539104, -0.06058775521268161, -0.07271079546310756, -0.07714243697097509, -0.0831230771521438, -0.08575314188973605,
        -0.08560191387078384, -0.08320400667905192, -0.07905176723053131, -0.07359025117536765, -0.06721441398291579, -0.06379308473952112,
        -0.05667478137413839, -0.049407884668186214, -0.042213915785481455, -0.035270197176465276, -0.028713570759104762, -0.02264448285549439,
        -0.017131257328728562, -0.014596723047428501, -0.00998572320973507, -0.00598892688195921, -0.002595406670123994, 0.0002197168789810029,
        0.0024919522489378204, 0.004264465318363992, 0.0055854710770269775, 0.006092546734996501, 0.0068323023443545485, 0.007249312109176895,
        0.007394061745222475, 0.007314643100658848, 0.007055932428846301, 0.006659010903054642, 0.006160796564347588, 0.005884053830805097,
        0.00529359195992027, 0.004675055918124589, 0.004050243831668857, 0.003436962182911987, 0.0028493139610611786, 0.002298030290557589,
        0.0017908284272032044, 0.0015554366800757688, 0.0011231447861632128, 0.0007434659870757701, 0.0004164560476817067, 0.00014076001439926238,
    ]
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

    private func steps(remaining: Double) -> Int? {
        var lift = LoomGlassLensSprings()
        lift.place(.zero, progress: 0)
        lift.move(to: .zero, progress: 1, receipt: 0)
        lift.startQueued(replaying: true, grid: nil, timerTime: nil)
        let misses = (0..<400).map { n in (n, abs(1 - lift.progress(at: (Double(n) + 0.5) / 300, grid: nil) - remaining)) }.sorted { $0.1 < $1.1 }
        return misses[0].1 < 0.05 * misses[1].1 ? misses[0].0 : nil
    }

    private func score(_ observed: [(Frame, Double)], start: Frame, line: UInt = #line) throws {
        var counted = 0
        for (f, remaining) in observed where f.target > start.target && remaining > 1e-4 {
            let link = (f.timestamp - start.timestamp) * 300
            let got = try XCTUnwrap(steps(remaining: remaining), "no step gives \(remaining)", line: line)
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
            let depth = 2.25 / 200
            var checked = 0
            for i in 9...70 {
                deliver(recording[i])
                view.renderer.tickMetalPress(m, layer: l)
                let shown = recording[i + 1]
                guard shown.target > recording[11].target, let st = m.pressState else { continue }
                let expected = 1 + depth - depth * flexSteps[i - 11]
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
            try score(seen, start: recording[9])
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
