import CLoomBridge
import Foundation
import LoomBridge

public enum LoomStandardLibrary {
    static let all: [LoomLibrary] = {
        var input = LoomRustReader((try? loom_cli_request(2, [], 0).bytes()) ?? [])
        return input.byte() == 0 ? input.items(minimum: 16, LoomLibrary.init) ?? [] : []
    }()
    static func declared(_ name: String) -> LoomLibrary { all.first { $0.name == name } ?? LoomLibrary(name: name, summary: "", functions: []) }

    public static let format = declared("format")
    public static let text = declared("text")
    public static let time = declared("time")
    public static let motion = declared("motion")
    public static let p2d = declared("p2d")
    public static let g3d = declared("g3d")
    public static let audio = declared("audio")
    public static let scroll = declared("scroll")
    public static let haptic = declared("haptic")
    public static let effects = declared("effects")
    public static let theme = declared("theme")

    public static var pluginActions: [String: ([Value], LoomCall) -> Void] = [:]
    public static var scopedPluginQueries: [String: ([Value], AnyObject?) -> Value] = [:]
    public static var environmentQueries: [String: ([Value], LoomEnvironment?) -> Value] = {
        var queries: [String: ([Value], LoomEnvironment?) -> Value] = [:]
        #if canImport(AppKit) && canImport(CoreText)
        for name in LoomTextMeasure.environmentQueryNames {
            queries[name] = { LoomTextMeasure.query(name, $0, environment: $1) }
        }
        #endif
        return queries
    }()

    public static var reduceMotionOverride: Bool?

    public static var reduceMotionSource: (current: () -> Bool, observe: (@escaping () -> Void) -> () -> Void)?

    public static var reduceMotion: Bool { reduceMotionOverride ?? reduceMotionSource?.current() ?? false }

    static let minimumTickMs = 33.0
    static var clockFactory: ((Double, Bool, @escaping () -> Bool) -> () -> Void)?

    package static var hostTime: LoomHostTime?

    private static var wallTime: Double { hostTime?.date() ?? Date().timeIntervalSince1970 }

    static let maximumClockIntervalSeconds = 9_000_000_000.0

    static func clock(intervalMs: Double, aligned: Bool, fire: @escaping () -> Bool) -> () -> Void {
        let milliseconds = max(minimumTickMs, intervalMs.isFinite ? intervalMs : 1000)
        let interval = min(milliseconds / 1000, maximumClockIntervalSeconds)
        if let clockFactory { return clockFactory(interval * 1000, aligned, fire) }
        if let hostTime { return hostTime.clock(interval, aligned: aligned, fire: fire) }
        let leeway = DispatchTimeInterval.milliseconds(Int(min(interval * 100, 50)))
        if aligned { return LoomAlignedClock.start(interval: interval, leeway: leeway, fire: fire) }
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.setEventHandler { if !fire() { timer.cancel() } }
        timer.schedule(deadline: .now() + interval, repeating: interval, leeway: leeway)
        timer.resume()
        return { timer.cancel() }
    }

    static func resumes(_ args: [Value], _ call: LoomCall, restartIndex i: Int) -> Bool {
        guard let previous = call.previous else { return false }
        return (i < previous.count ? previous[i] : .null) == (i < args.count ? args[i] : .null)
    }

    static func implement(_ l: LoomLibraries) {
        for f in p2d.functions + g3d.functions + audio.functions + scroll.functions + haptic.functions + effects.functions {
            let name = f.name
            switch f.kind {
            case .action: l.implementAction(name) { args, call in pluginActions[name]?(args, call) }
            case .pure: l.implement(name) { _ in .null }
            case .source: l.implementSource(name) { _, _, _ in {} }
            case .async: break
            }
        }
        l.implementSource("time.tick") { args, call, emit in
            let limit = max(0, args.count > 1 ? (args[1].asInt ?? 0) : 0)
            let running = args.count > 3 ? args[3].isTruthy : true
            let resume = resumes(args, call, restartIndex: 2)
            var count = resume ? max(0, call.current.asInt ?? 0) : 0
            if !resume { emit(.int(0)) }
            let cap = limit > 0 ? limit : Int.max
            guard running, count < cap else { return {} }
            return clock(intervalMs: args.first?.asDouble ?? 1000, aligned: false) {
                count += 1
                emit(.int(count))
                return count < cap
            }
        }
        l.implementSource("theme.key") { _, call, emit in
            guard let reader = call.renderer as? LoomThemeReader else {
                emit(.null)
                return {}
            }
            let cancel = reader.loomObserveTheme { [weak reader] in
                guard let reader else { return }
                emit(reader.loomThemeKey)
            }
            emit(reader.loomThemeKey)
            return cancel
        }
        l.implementSource("theme.scale") { _, call, emit in
            guard let reader = call.renderer as? LoomThemeReader else { return {} }
            let cancel = reader.loomObserveTheme { [weak reader] in
                guard let reader else { return }
                emit(reader.loomBackingScale)
            }
            emit(reader.loomBackingScale)
            return cancel
        }
        l.implementSource("theme.components") { args, call, emit in
            let color = args.first ?? .null
            guard let reader = call.renderer as? LoomThemeReader else {
                emit(.null)
                return {}
            }
            let cancel = reader.loomObserveTheme { [weak reader] in
                guard let reader else { return }
                emit(reader.loomColorComponents(color))
            }
            emit(reader.loomColorComponents(color))
            return cancel
        }
        l.implementSource("motion.reduced") { _, _, emit in
            emit(.bool(reduceMotion))
            return reduceMotionSource?.observe { emit(.bool(reduceMotion)) } ?? {}
        }
        l.implementSource("time.now") { args, _, emit in
            emit(.double(wallTime))
            guard args.count < 2 || args[1].isTruthy else { return {} }
            return clock(intervalMs: args.first?.asDouble ?? 1000, aligned: true) {
                emit(.double(wallTime))
                return true
            }
        }
        l.implementAction("time.cancelAwaits") { _, call in call.cancelPendingAwaits() }
        l.implement("time.media") { _ in .double(LoomTraceClock.uptime()) }
        l.implementAsync("time.sleep") { args, call in
            let raw = args.first?.asDouble ?? 0
            let ms = raw.isFinite ? max(0, min(3_600_000, raw)) : 0
            if ms <= 0 {
                call.reply(.bool(true))
                return
            }
            if let hostTime { return call.onCancel(hostTime.wait(ms / 1000) { call.reply(.bool(true)) }) }
            let item = DispatchWorkItem { call.reply(.bool(true)) }
            call.onCancel { item.cancel() }
            DispatchQueue.main.asyncAfter(deadline: .now() + ms / 1000.0, execute: item)
        }
        l.implementSource("time.frame") { args, call, emit in
            let running = args.count > 2 ? args[2].isTruthy : true
            let resume = resumes(args, call, restartIndex: 1)
            var elapsed = resume ? max(0, call.current.asFiniteDouble ?? 0) : 0
            if !resume { emit(.int(0)) }
            let exact = args.count > 3 ? args[3].isTruthy : false
            guard running, let driver = call.renderer as? LoomFrameDriver else { return {} }
            return driver.loomFrames(maxFps: args.first?.asDouble ?? 0) { dt in
                guard dt > 0 else { return }
                elapsed += min(dt, 0.25) * 1000
                let rounded = elapsed.rounded()
                emit(exact ? .double(elapsed) : .int(rounded < Double(Int.max) ? Int(rounded) : Int.max))
            }
        }
        for name in LoomTextMeasure.standardQueryNames {
            l.implement(name) { LoomTextMeasure.query(name, $0) }
        }
        #if canImport(AppKit) && canImport(CoreText)
        l.implement("text.glyphCount") { args in LoomTextMeasure.glyphCount(args.first?.text ?? "").map(Value.int) ?? .null }
        l.implement("text.rightToLeft") { args in .bool(LoomTextMeasure.rightToLeft(args.first?.text ?? "")) }
        #endif
    }
}
