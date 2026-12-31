#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation

public final class LoomWindowFrames: LoomFrameScreen {
    public static var current: () -> LoomWindowFrames? = { nil }
    public static var driving: (LoomHostWindow?) -> LoomWindowFrames? = { _ in nil }
    private static let interval = 0.09

    private final class Link: LoomDisplayLink {
        let frames: LoomWindowFrames
        let step: (LoomFrameTick) -> Void
        var rate: LoomFrameRatePreference?
        var isValid = true

        init(_ frames: LoomWindowFrames, _ step: @escaping (LoomFrameTick) -> Void) { (self.frames, self.step) = (frames, step) }
        deinit { frames.linksChanged() }

        func setRate(_ rate: LoomFrameRatePreference?) {
            guard rate != self.rate else { return }
            self.rate = rate
            frames.setRate(rate, of: self)
        }

        func invalidate() {
            isValid = false
            frames.linksChanged()
        }
    }

    private struct Reference { weak var link: Link? }

    private let request: (Double) -> Void
    private let now: () -> Double
    private var references: [Reference] = []
    private var links: [LoomClockLink] = []
    private var clock = LoomClockWindow()
    private let atOnce: LoomClockFrame
    private var watch: DispatchSourceTimer?
    private var isStepping = false
    private var position = 0
    private var patience = 0.0
    private var asked = (at: -Double.infinity, grace: 0.0)
    private var promised: (() -> Void)?
    public var frameRate: Int { clock.rate }

    public init(now: @escaping () -> Double = { LoomHostClock.now }, request: @escaping (Double) -> Void) {
        (self.now, self.request) = (now, request)
        atOnce = loom_clock_window(&clock, &links, 0, 0, 0, false)
    }

    deinit { watch?.cancel() }

    public var isRunning: Bool { references.contains { $0.link?.isValid == true } }

    public func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        let link = Link(self, step)
        references.append(Reference(link: link))
        links.append(LoomClockLink(minimum: 0, maximum: 0, preferred: 0, made: now(), last: -.infinity, target: -.infinity, timestamp: 0, due: false, changed: false))
        linksChanged()
        return link
    }

    private func setRate(_ rate: LoomFrameRatePreference?, of link: Link) {
        if let index = references.firstIndex(where: { $0.link === link }) {
            links[index].minimum = rate?.minimum ?? 0
            links[index].maximum = rate?.maximum ?? 0
            links[index].preferred = rate?.preferred ?? 0
            if isStepping, index > position, links[index].last >= 0 { links[index].changed = true }
        }
        linksChanged()
    }

    public func step(at time: Double, refresh told: Double = 0) {
        promised = nil
        deliver(at: time, refresh: told, drawn: true)
    }

    public static func currentChanged() { LoomPlatformScreens.changed() }

    private func deliver(at time: Double, refresh: Double, drawn: Bool) {
        var frame = loom_clock_window(&clock, &links, links.count, time, refresh, drawn)
        if frame.changed {
            LoomPlatformScreens.changed()
            frame = loom_clock_window(&clock, &links, links.count, time, refresh, drawn)
        }
        guard clock.stepped == time, !links.isEmpty else { return }
        patience = frame.patience
        isStepping = true
        for (index, link) in references.map(\.link).enumerated() where index < links.count {
            position = index
            if links[index].changed { _ = loom_clock_window(&clock, &links, links.count, clock.stepped, 0, false) }
            guard links[index].due else { continue }
            links[index].due = false
            guard let link, link.isValid else { continue }
            (links[index].last, links[index].target) = (clock.beat, clock.target)
            link.step(LoomFrameTick(timestamp: links[index].timestamp, target: clock.target, duration: clock.period))
        }
        let hasSteppedInside = !isStepping
        isStepping = false
        if hasSteppedInside || patience == 0 {
            removeEndedLinks()
            frame = loom_clock_window(&clock, &links, links.count, time, refresh, false)
            patience = frame.patience
        }
        settle(frame)
    }

    func brings(_ draw: @escaping () -> Void) -> Bool {
        guard isRunning, now() - asked.at <= asked.grace else { return false }
        promised = draw
        return true
    }

    private func linksChanged() {
        patience = 0
        guard !isStepping else { return }
        removeEndedLinks()
        settle(atOnce)
    }

    private func removeEndedLinks() {
        for index in references.indices.reversed() where references[index].link?.isValid != true {
            references.remove(at: index)
            links.remove(at: index)
        }
    }

    private func settle(_ frame: LoomClockFrame) {
        guard !references.isEmpty else {
            defer { promised.take()?() }
            guard let watch else { return }
            watch.cancel()
            self.watch = nil
            return request(.infinity)
        }
        if watch == nil {
            clock.stepped = now()
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + Self.interval, repeating: Self.interval, leeway: .milliseconds(5))
            timer.setEventHandler { [weak self] in self?.stepWithoutFrames() }
            timer.resume()
            watch = timer
        }
        asked = (now(), frame.grace)
        request(frame.wait)
    }

    func stepWithoutFrames() {
        let time = now()
        let patience = patience > 0 ? patience : loom_clock_window(&clock, &links, links.count, clock.stepped, 0, false).patience
        guard time - clock.stepped >= patience else { return }
        LoomPlatformScreens.changed()
        deliver(at: time, refresh: 0, drawn: false)
    }
}

enum LoomPlatformScreens {
    static let givesPassedTime = true
    static var current: LoomFrameScreen? { LoomWindowFrames.current() }
    private static var observers: [Int: () -> Void] = [:]
    private static var observed = 0

    static func observe(_ changed: @escaping () -> Void) -> () -> Void {
        observed += 1
        let id = observed
        observers[id] = changed
        return { observers[id] = nil }
    }

    static func changed() { observers.sorted { $0.key < $1.key }.forEach { $0.value() } }
}
#endif
