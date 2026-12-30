import CLoomHost
import Foundation
import LoomCore

final class SegmentStrip {
    public weak var element: Element?
    var slides = true
    private var state = LoomSegmentsState()

    init(_ element: Element) { self.element = element }

    var offset: CGFloat { state.scrollOffset }
    var isHeld: Bool { state.isTracking }

    func update(_ e: Element, _ layout: SegmentsLayout, at time: Double) {
        let overlaps = e.style.overlapping, (restarts, change) = state.follow(e.style.steps, overlapping: overlaps, index: layout.selected, count: layout.slots.count)
        perform(change, at: time)
        state.layout = layout.shape
        perform(state.apply(index: layout.selected, position: e.style.position, count: layout.slots.count, resets: restarts,
                            clears: LoomSegmentSelection.allowsNone(e.style.value, overlapping: overlaps)), at: time)
        _ = state.fitViewport()
    }

    func reveal(_ index: Int) { state.reveal(at: CGFloat(index)) }

    func press(at p: CGPoint, time: Double) {
        if state.press(at: p) { perform(state.lift(permitted: false), at: time) }
    }

    func drag(to p: CGPoint, time: Double) { perform(state.drag(to: p), at: time) }

    func release(at p: CGPoint, time: Double) -> Int? {
        let (pick, change) = state.release(at: p)
        perform(change, at: time)
        return pick?.index
    }

    func cancel(at time: Double) { perform(state.cancel(), at: time) }

    private func perform(_ change: LoomSegmentsState.Change, at time: Double) {
        guard case let .selection(target, animated) = change else { return }
        state.select(target, animated: animated && slides, now: time, reduceMotion: !slides)
    }
}

struct SegmentsLayout {
    let rect: CGRect
    let shape: LoomSegmentsLayout
    let slots: [CGRect]
    let selected: Int?

    var limit: CGFloat { shape.maximumScrollOffset }

    init(_ e: Element, _ type: Typesetter, scrolledBy offset: CGFloat = 0) {
        let s = e.style, options = LoomSegmentOption.read(s.steps), face = Self.face(e, type)
        rect = CGRect(origin: .zero, size: e.layerFrame.size)
        let labels = options.map { type.line($0.title, face, Ink(0, 0, 0)) }
        shape = LoomSegmentsLayout(bounds: rect, labelSizes: Self.sizes(labels, options), style: s, rightToLeft: e.rightToLeft, fillsHeight: true)
        slots = shape.slots(scrollOffset: offset)
        selected = LoomSegmentSelection.index(of: s.value, count: labels.count, overlapping: s.overlapping)
    }

    private static func face(_ e: Element, _ type: Typesetter) -> Face {
        type.palette.face(LoomSegmentsGeometry.titleFont(e.effectiveFont, compact: e.style.compact))
    }

    private static func sizes(_ labels: [TextBlock], _ options: [LoomSegmentOption]) -> [CGSize] {
        zip(labels, options).map { LoomSegmentsGeometry.itemSize(text: $0.size, iconCount: $1.icons.count) }
    }

    static func measure(_ e: Element, _ type: Typesetter, maxWidth: CGFloat) -> CGSize? {
        let options = LoomSegmentOption.read(e.style.steps), face = face(e, type)
        let widths = sizes(options.map { type.line($0.title, face, Ink(0, 0, 0)) }, options).map(\.width)
        return LoomSegmentsGeometry.size(e.style, labelWidths: widths, hasIcons: options.contains { !$0.icons.isEmpty }, maxWidth: maxWidth)
    }

    func index(at p: CGPoint) -> Int? { rect.contains(p) ? shape.pressedSlot(at: p, slots: slots) : nil }
}

extension Element {
    var segmentBackdrop: Value {
        guard style.backdrop != .null, GlassSetting.active == .flat else { return style.backdrop }
        return style.desktopBackdrop
    }

    var glassBackdrop: Value {
        guard kind == .segments else { return style.backdrop }
        let value = segmentBackdrop
        let keepsPlate = value == .null && (GlassSetting.active == .flat || !style.pathData.isEmpty)
        return keepsPlate ? .null : LoomSegmentsGeometry.glass(value)
    }
}

extension Painter {
    func strip(_ e: Element) -> SegmentStrip {
        let id = ObjectIdentifier(e)
        if let known = segmentStrips[id], known.element === e { return known }
        let made = SegmentStrip(e)
        segmentStrips[id] = made
        return made
    }

    func segmentsLayout(_ e: Element) -> SegmentsLayout {
        let strip = strip(e)
        strip.slides = !reducesMotion
        if strip.isHeld, pressed !== e || e.style.disabled { strip.cancel(at: clock.now) }
        let layout = SegmentsLayout(e, type, scrolledBy: strip.offset), offset = strip.offset
        strip.update(e, layout, at: clock.now)
        return strip.offset == offset ? layout : SegmentsLayout(e, type, scrolledBy: strip.offset)
    }

    public func scrollsTitles(_ e: Element) -> Bool { e.kind == .segments && segmentsLayout(e).limit > 0 }

    func holdTitles(_ e: Element, at p: CGPoint) {
        let layout = segmentsLayout(e)
        guard layout.index(at: p) != nil else { return }
        strip(e).press(at: p, time: clock.now)
        requestHostFrame(263)
    }

    func dragTitles(_ e: Element, to p: CGPoint) {
        let strip = strip(e)
        guard strip.isHeld else { return }
        _ = segmentsLayout(e)
        strip.drag(to: p, time: clock.now)
        requestHostFrame(264)
    }

    func releaseTitles(_ e: Element, at p: CGPoint?) -> Int? {
        let strip = strip(e)
        guard strip.isHeld else { return nil }
        defer { requestHostFrame(265) }
        guard let p else {
            strip.cancel(at: clock.now)
            return nil
        }
        return strip.release(at: p, time: clock.now)
    }

    func segment(of e: Element, at p: CGPoint) -> Int? {
        return segmentsLayout(e).index(at: p)
    }
}
