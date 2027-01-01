#if LOOM_PORTABLE
import Foundation
import LoomApp; import LoomCore
import LoomCoreAnimation
import LoomNavigation

enum LoomRunProperty: UInt8 {
    case opacity, cornerRadius, borderWidth, position, bounds, transform, backgroundColor, borderColor, colors, locations, startPoint, endPoint
    case path, fillColor, strokeColor, lineWidth, miterLimit, strokeStart, strokeEnd, contents, transition, arrival
}

struct LoomRunPose: Equatable {
    fileprivate struct Part: Equatable {
        let id: UInt8, overModel: UInt32, run: UInt64, numbers: [Double]

        func callAsFunction(_ index: Int, over model: CGFloat = 0) -> CGFloat { CGFloat(numbers[index]) + (overModel >> index & 1 == 1 ? model : 0) }
    }

    fileprivate var parts: [Part] = []
    private(set) var contents: LoomPixelImage?, path: LoomShapePath?, transition: LoomLayerFade?, arrival: LoomContentsFade?

    init() {}

    fileprivate init(_ parts: [Part], _ entries: [LoomLayerRuns.Entry]) {
        self.parts = parts
        for part in parts {
            guard let content = entries.first(where: { $0.id == part.run })?.content else { continue }
            let progress = part.numbers[0]
            switch content {
            case let .images(images): contents = images[min(images.count - 1, max(0, Int(progress)))]
            case let .paths(from, to): path = from.moved(to: to, by: CGFloat(progress)) ?? (progress < 1 ? from : to)
            case let .still(still): transition = LoomLayerFade(image: still?.image, frame: still?.frame ?? .null, part: CGFloat(progress))
            case let .arrival(start): arrival = LoomContentsFade(start: start, progress: progress)
            }
        }
    }

    static func == (a: Self, b: Self) -> Bool { a.parts == b.parts }

    private func part(_ property: LoomRunProperty, uncovered: Bool = false) -> Part? {
        let id = property.rawValue
        return (uncovered ? nil : parts.first { $0.id == id | 0x80 }) ?? parts.first { $0.id == id }
    }

    func shows(_ property: LoomRunProperty) -> Bool { part(property) != nil }

    func number(_ property: LoomRunProperty, over model: CGFloat, in range: ClosedRange<CGFloat> = 0 ... .greatestFiniteMagnitude, uncovered: Bool = false) -> CGFloat? {
        part(property, uncovered: uncovered).map { min(range.upperBound, max(range.lowerBound, $0(0, over: model))) }
    }

    private func numbers(_ property: LoomRunProperty, over model: () -> [CGFloat]) -> [CGFloat]? {
        guard let part = part(property) else { return nil }
        guard part.overModel != 0 else { return part.numbers.map { CGFloat($0) } }
        let model = model()
        return model.count == part.numbers.count ? zip(part.numbers, model).map { CGFloat($0) + $1 } : model
    }

    private static func color(_ n: ArraySlice<CGFloat>) -> LoomColor {
        .loomSRGB(red: n[n.startIndex], green: n[n.startIndex + 1], blue: n[n.startIndex + 2], alpha: n[n.startIndex + 3])
    }

    func color(_ property: LoomRunProperty, over model: LoomColor?) -> LoomColor? {
        numbers(property) { LoomAnimatedValue.channels(model ?? .clear) }.map { Self.color($0[...]) }
    }

    func colors(over model: [LoomColor]?) -> [LoomColor]? {
        numbers(.colors) { (model ?? []).flatMap(LoomAnimatedValue.channels) }.map { n in stride(from: 0, to: n.count, by: 4).map { Self.color(n[$0 ..< $0 + 4]) } }
    }

    func locations(over model: [NSNumber]?) -> [Double]? { numbers(.locations) { (model ?? []).map { CGFloat($0.doubleValue) } }?.map { Double($0) } }

    func point(_ property: LoomRunProperty, over model: CGPoint) -> CGPoint? { part(property).map { CGPoint(x: $0(0, over: model.x), y: $0(1, over: model.y)) } }

    func rect(_ property: LoomRunProperty, over model: CGRect) -> CGRect? {
        part(property).map { CGRect(x: $0(0, over: model.minX), y: $0(1, over: model.minY), width: max(0, $0(2, over: model.width)), height: max(0, $0(3, over: model.height))) }
    }

    var transform: LoomTransform? { part(.transform).map { LoomTransform(a: $0(0), b: $0(1), c: $0(4), d: $0(5), tx: $0(12), ty: $0(13)) } }

    fileprivate func differs(from other: Self) -> Bool {
        let seen = { (pose: Self) in pose.parts.filter { $0.id != LoomRunProperty.arrival.rawValue } }
        return seen(self) != seen(other)
    }
}

struct LoomLayerStill {
    let image: LoomPixelImage, frame: CGRect
}

struct LoomLayerFade: Equatable {
    let image: LoomPixelImage?, frame: CGRect, part: CGFloat
}

public struct LoomContentsFade: Equatable {
    public let start, progress: Double
}

struct LoomLayerRun {
    struct Options: OptionSet {
        let rawValue: UInt64
        static let completes = Options(rawValue: 1), additive = Options(rawValue: 2), stays = Options(rawValue: 4), repeats = Options(rawValue: 8)
        static let discrete = Options(rawValue: 16), fillsBefore = Options(rawValue: 32), fillsAfter = Options(rawValue: 64)
        fileprivate static let curve = Options(rawValue: 128), fromShown = Options(rawValue: 256), hasModel = Options(rawValue: 512), centered = Options(rawValue: 1024)
    }

    enum Content {
        case images([LoomPixelImage]), paths(LoomShapePath, LoomShapePath), still(LoomLayerStill?), arrival(Double)
    }

    let path: String
    var options: Options, content: Content?
    fileprivate var model: LoomAnimatedValue?, isCentered = false
    fileprivate let width: Int, timing: [UInt64]
    private let values: [LoomAnimatedValue]

    init(_ path: String, from: LoomAnimatedValue?, to: LoomAnimatedValue, _ curve: LoomCurve, _ options: Options = [], model: LoomAnimatedValue? = nil) {
        var words: [UInt64] = []
        words.append(curve)
        (self.path, values, timing, self.model) = (path, [from, to].compactMap { $0 }, words, model)
        self.options = options.union(from == nil ? [.curve, .fromShown] : .curve)
        width = max(from?.width ?? 0, to.width)
    }

    init(_ path: String, _ values: [LoomAnimatedValue], begin: Double, duration: Double, offset: Double = 0, times: [Double] = [], curves: [LoomTiming] = [], whole: LoomTiming? = nil, _ options: Options = []) {
        var words = [begin, duration, offset].map(\.bitPattern) + [UInt64(times.count)] + times.map(\.bitPattern) + [UInt64(curves.count)]
        for curve in curves { words.append(curve.points) }
        words.append(whole == nil ? 0 : 1)
        if let whole { words.append(whole.points) }
        (self.path, self.values, self.options, timing, width) = (path, values, options, words, values.map(\.width).max() ?? 0)
    }

    fileprivate func words(_ id: UInt64, replacing old: UInt64, at place: UInt64?, _ now: Double) -> [UInt64] {
        let all = options.union(model == nil ? [] : .hasModel).union(isCentered ? .centered : [])
        var words: [UInt64] = [3, now.bitPattern, place ?? .max, old, id, all.rawValue, UInt64(path.utf8.count)], word: UInt64 = 0
        for (index, byte) in path.utf8.enumerated() {
            word |= UInt64(byte) << (8 * (index & 7))
            if index & 7 == 7 || index == path.utf8.count - 1 { words.append(word); word = 0 }
        }
        model?.write(to: &words)
        words.append(UInt64(values.count))
        for value in values { value.write(to: &words) }
        return words + timing
    }
}

private extension LoomTiming {
    var points: (Double, Double, Double, Double) {
        switch self {
        case let .bezier(a, b, c, d): return (a, b, c, d)
        case let .named(name): return LoomAnimationTiming.presetPoints[Int(LoomAnimationTiming.presetIndex(name))]
        }
    }
}

final class LoomLayerRuns: LoomHostMotionPlayer, LoomPlayedLayer {
    fileprivate struct Entry {
        let id: UInt64, key: String, width: Int, content: LoomLayerRun.Content?
    }

    private weak var layer: SimpleLayer?
    private var place: UInt64?, entries: [Entry] = []
    private(set) var pose = LoomRunPose(), transitionEnd: Double?, tracks: [(UInt64, UInt8)] = []
    private var attached = false, alarm: Double?, nextEvent: Double?, flags: UInt64 = 0

    init(_ layer: SimpleLayer) { self.layer = layer }

    static func of(_ layer: SimpleLayer) -> LoomLayerRuns {
        if let runs = layer.runs { return runs }
        let runs = LoomLayerRuns(layer)
        layer.runs = runs
        return runs
    }

    package var room: Int { entries.reduce(0) { $0 + 15 + 2 * max(16, $1.width) } }
    var keys: [String] { entries.map(\.key) }
    var moves: Bool { flags & 4 != 0 }
    var isWaiting: Bool { flags & 1 == 0 && (flags & 2 == 0 || layer?.isAttached != true) }
    var isTracked: Bool { !tracks.isEmpty }
    var movesIn: LoomHostWindow? { layer?.movesIn }

    func add(_ run: LoomLayerRun, forKey key: String, completion: ((Bool) -> Void)? = nil) {
        var run = run
        if completion != nil { run.options.insert(.completes) }
        run.isCentered = layer?.anchorPoint == CGPoint(x: 0.5, y: 0.5)
        if run.model == nil, run.path.hasPrefix("transform") { run.model = layer?.modelValue(of: "transform") }
        let timeline = LoomHostMotion.timeline, id = timeline.run(), old = entries.first { $0.key == key }?.id ?? 0
        entries.append(Entry(id: id, key: key, width: run.width, content: run.content))
        attached = attached || layer?.isAttached == true
        let words = run.words(id, replacing: old, at: place, LoomHostMotion.now())
        timeline.play(words, id, on: self, isNew: place == nil, done: completion)
        if !entries.isEmpty { LoomHostMotion.play(self) }
    }

    private func stop(_ id: UInt64) {
        guard let place else { return }
        LoomHostMotion.timeline.change([4, LoomHostMotion.now().bitPattern, place, id])
    }

    func remove(_ key: String) { if let entry = entries.first(where: { $0.key == key }) { stop(entry.id) } }
    func removeAll() { stop(.max) }
    func removeUnattended() { stop(.max - 1) }
    func cover() { stop(.max - 2) }
    func settle() { stop(0) }

    func turn(_ t: LoomTransform) {
        guard let place, pose.shows(.transform) else { return }
        LoomHostMotion.timeline.change([5, place] + [t.a, t.b, t.c, t.d, t.tx, t.ty].map { Double($0).bitPattern })
    }

    func leaveIfGone() {
        let inside = layer?.isAttached == true, isLost = layer == nil || (attached && !inside)
        attached = inside
        if isLost { removeAll() }
    }

    func advance(to time: TimeInterval) -> Bool { !isWaiting || nextEvent != nil }

    package func show(_ words: ArraySlice<UInt64>) {
        let first = words.startIndex, sizes = words[first + 1], count = Int(sizes & 0xffff), number = { (at: Int) in Double(bitPattern: words[at]) }
        let ids = words[first + 4 ..< first + 4 + count]
        entries.removeAll { !ids.contains($0.id) }
        place = entries.isEmpty ? nil : words[first]
        flags = sizes >> 48
        nextEvent = number(first + 2).isNaN ? nil : number(first + 2)
        transitionEnd = number(first + 3).isNaN ? nil : number(first + 3)
        var at = ids.endIndex
        tracks = (0 ..< Int(sizes >> 32 & 0xffff)).map { (words[at + 2 * $0], UInt8(words[at + 2 * $0 + 1])) }
        at += 2 * tracks.count
        var parts: [LoomRunPose.Part] = []
        while at < words.endIndex {
            let head = words[at], end = at + 2 + Int(head >> 8 & 0xff_ffff)
            parts.append(.init(id: UInt8(head & 0xff), overModel: UInt32(head >> 32), run: words[at + 1], numbers: words[at + 2 ..< end].map { Double(bitPattern: $0) }))
            at = end
        }
        if entries.isEmpty { LoomHostMotion.stop(self) }
        show(LoomRunPose(parts, entries))
        if entries.isEmpty, layer?.runs === self { layer?.runs = nil }
        setAlarm()
    }

    private func show(_ next: LoomRunPose) {
        guard next != pose else { return }
        let changes = next.differs(from: pose)
        pose = next
        if isTracked { layer?.bump() } else if changes { layer?.changed() } else { layer?.redraw() }
    }

    private func setAlarm() {
        guard let next = nextEvent, next < alarm ?? .infinity else { return }
        alarm = next
        LoomHostMotion.later(min(3600, max(0.001, next - LoomHostMotion.now()))) { [weak self] in
            guard let self, self.alarm == next else { return }
            self.alarm = nil
            guard let window = self.layer?.shownWindow, let system = window.system else { return self.wake() }
            system.perform(in: window, self.wake)
        }
    }

    private func wake() {
        leaveIfGone()
        settle()
        if advance(to: LoomHostMotion.now()) { LoomHostMotion.play(self) } else { LoomHostMotion.stop(self) }
    }
}
#endif
