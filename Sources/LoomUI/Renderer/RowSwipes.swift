import CLoomHost
import Foundation
import LoomCore

typealias SwipeOption = LoomSwipeOptionFields

final class SwipeIcon {
    let name: String
    let picture = loom_image_create()
    let icon: LoomSwipeLayout.Icon
    let isFlipped: Bool
    private let play: (Bool) -> Void
    private(set) var isPlaying = false

    init(_ id: String, size: CGSize, offset: CGFloat, isFlipped: Bool, play: @escaping (Bool) -> Void) {
        (name, icon, self.isFlipped, self.play) = ("swipe:\(picture):" + id, LoomSwipeLayout.Icon(size: size, offset: offset, fits: false), isFlipped, play)
    }

    deinit { loom_image_close(picture) }

    func setPlaying(_ playing: Bool) {
        guard isPlaying != playing else { return }
        isPlaying = playing
        play(playing)
    }
}

final class RowSwipe {
    weak var element: Element?
    let id: String
    let layout: LoomSwipeLayout
    let icons: [SwipeIcon?]
    var state: LoomRustSwipe
    var motion: LoomSwipeMotion { state.run.motion }
    var direction: CGFloat { state.run.direction }
    var pressed: Int? { state.pressed }

    init(_ e: Element, _ row: LoomRustSwipe, layout: LoomSwipeLayout, icons: [SwipeIcon?]) {
        (element, id, state, self.layout, self.icons) = (e, e.style.id, row, layout, icons)
    }

    func playIcons() {
        for (index, icon) in icons.enumerated() { icon.map { $0.setPlaying(motion.playsIcon(index, in: layout, playing: $0.isPlaying)) } }
    }

    func stopIcons() { icons.forEach { $0?.setPlaying(false) } }
}

final class RowSwipes {
    private struct WheelStart {
        private var last: Double?
        private(set) var isFirst = true

        mutating func note(at time: Double, within timeout: Double) {
            isFirst = last.map { time < $0 || time - $0 > timeout } ?? true
            last = time
        }

        mutating func end() { (last, isFirst) = (nil, true) }
    }

    private let type: Typesetter
    private let images: Images
    private let clock: Clock
    var perform: (Int32, Element, [Value]) -> Void = { _, _, _ in }
    var reducesMotion: () -> Bool = { false }
    var allows: ((CGFloat) -> Bool)?
    var needsHorizontalStart = false
    var isInverted: () -> Bool = { true }
    private var start = WheelStart()
    var makeIcon: ((SwipeOption, CGFloat) -> SwipeIcon?)?
    var onChange: ((String?) -> Void)?
    private var shownId: String?
    private(set) var open: RowSwipe? { didSet { noteChange() } }
    private var closing: [RowSwipe] = [] { didSet { noteChange() } }
    private var held: LoomRustSwipe.Kind?
    private var view: (element: Element, distance: CGFloat)?

    init(type: Typesetter, images: Images, clock: Clock) {
        (self.type, self.images, self.clock) = (type, images, clock)
    }

    var tracks: Bool { held != nil || view != nil }
    var tracksRow: Bool { held == .row }
    var tracksReveal: Bool { tracksRow || held == .drag }
    var elements: [Element] { ([open] + closing).compactMap { $0?.element } }
    var isEmpty: Bool { open == nil && closing.isEmpty }

    func noteWheel(within timeout: Double) { start.note(at: clock.now, within: timeout) }
    func endWheel() { start.end() }
    func mayBeginRow(dx: Double, dy: Double) -> Bool { !needsHorizontalStart || start.isFirst && LoomSwipeStart.isSideways(dx: dx, dy: dy) }

    private func noteChange() {
        let id = (open ?? closing.last)?.id
        guard id != shownId else { return }
        shownId = id
        onChange?(id)
    }

    func picture(named name: String) -> UInt32? {
        guard name.hasPrefix("swipe:") else { return nil }
        return ([open] + closing).lazy.compactMap { $0?.icons.lazy.compactMap { $0 }.first { $0.name == name } }.first?.picture
    }

    func offset(_ e: Element) -> CGFloat {
        guard !isEmpty else { return 0 }
        let swipe = open?.element === e ? open : closing.first { $0.element === e }
        return swipe.map { $0.layout.header($0.motion).offset } ?? 0
    }

    func beginView(_ e: Element, by dx: CGFloat) {
        view = (e, dx)
    }

    func move(by dx: CGFloat) {
        view?.distance += dx
    }

    func lift(cancelled: Bool = false) {
        held = nil
        guard let (e, moved) = view else { return }
        view = nil
        guard !cancelled, let hit = LoomViewSwipe.triggered(e, dx: moved) else { return }
        perform(hit.action, e, [.int(hit.direction)])
    }

    @discardableResult
    func close() -> Bool {
        lift(cancelled: true)
        guard let swipe = open, !swipe.state.run.isFilling, swipe.motion.wantsOpen else { return false }
        swipe.state.close(at: clock.now, animated: !reducesMotion())
        requestHostFrame(195)
        return true
    }

    private func make(_ e: Element, _ row: LoomRustSwipe) -> RowSwipe? {
        guard let fields = e.swipeFields else { return nil }
        let options = LoomSwipeOptionLists(fields).options(direction: row.run.direction, rightToLeft: row.rightToLeft)
        guard !options.isEmpty else { return nil }
        let size = CGSize(width: max(0, e.frame.width - CGFloat(max(0, fields["trailingInset"]?.asDouble ?? 0))), height: e.frame.height)
        let (layout, icons) = layout(options, row.run.direction, size: size, pills: fields["style"]?.asString == "pills")
        return RowSwipe(e, row, layout: layout, icons: icons)
    }

    private func title(_ option: SwipeOption, inside: Bool) -> TextBlock {
        let face = type.palette.face(FontSpec(size: inside ? 13 : 11, weight: "medium"))
        return type.line(option.title, face, inside ? type.palette.ink(option.iconColor, "white") : type.palette.ink(option.textColor, "secondary"))
    }

    private func layout(_ options: [SwipeOption], _ direction: CGFloat, size: CGSize, pills: Bool) -> (LoomSwipeLayout, [SwipeIcon?]) {
        let sample = type.line("", type.palette.face(FontSpec(size: 11, weight: "medium")), .clear), titleHeight = CGFloat((sample.ascent + sample.descent).rounded(.up))
        let side = LoomSwipeMetrics.metrics(for: size.height, hasVisualIcons: true, scale: 0.8, titleLineHeight: titleHeight).iconMaxSide
        let icons = options.map { makeIcon?($0, side) }
        let buttons = zip(options, icons).map { option, own -> LoomSwipeLayout.Button in
            let icon = own?.icon ?? (option.icon.isEmpty ? nil : images.size(option.icon).map { LoomSwipeLayout.Icon(size: $0) })
            let title = title(option, inside: icon == nil)
            return LoomSwipeLayout.Button(titleSize: CGSize(width: (title.widths.first ?? 0).rounded(.up), height: (title.ascent + title.descent).rounded(.up)), icon: icon)
        }
        let metrics = LoomSwipeMetrics.fitting(height: size.height, buttons: buttons, pills: pills, titleLineHeight: titleHeight)
        return (LoomSwipeLayout(metrics: metrics, buttons: buttons, direction: direction, size: size, scale: 2), icons)
    }
}

#if LOOM_PORTABLE
extension RowSwipes {
    func refusals(dx: Double, dy: Double, precise: Bool) -> (late: Bool, leading: Bool, trailing: Bool) {
        guard precise, abs(dx) > abs(dy), !tracks else { return (false, false, false) }
        return (!mayBeginRow(dx: dx, dy: dy), allows?(1) == false, allows?(-1) == false)
    }

    func holds(_ row: LoomRustSwipe) -> Bool { known(row) != nil }

    func playIcons() { ([open] + closing).forEach { $0?.playIcons() } }

    func forgetRust() {
        if open?.state.tracking == true || open?.pressed != nil {
            open?.stopIcons()
            open = nil
            held = nil
        }
        ([open] + closing).forEach { $0?.state.id = 0 }
    }

    func given(id: (Element) -> Int?) -> [LoomRustSwipe] {
        (closing + [open]).compactMap { swipe in
            guard let swipe, let e = swipe.element else { return nil }
            if swipe.state.id == 0 { swipe.state.id = id(e) ?? 0 }
            guard swipe.state.id != 0 else { return nil }
            var row = swipe.state
            if swipe.icons.contains(where: { $0 != nil }) {
                row.icons = swipe.icons.map { $0.map { .list([.string($0.name), .double(Double($0.icon.size.width)), .double(Double($0.icon.size.height)), .double(Double($0.icon.offset)), .bool($0.isFlipped)]) } ?? .null }
            }
            return row
        }
    }

    func take(_ rows: [LoomRustSwipe], held: LoomRustSwipe.Held?, element: (Int, Int32) -> Element?) {
        let old = ([open] + closing).compactMap { $0 }
        var active: RowSwipe?, others: [RowSwipe] = []
        for row in rows {
            guard let swipe = known(row) ?? element(row.id, row.node).flatMap({ make($0, row) }) else { continue }
            swipe.state = row
            if row.isOpen { active = swipe } else { others.append(swipe) }
        }
        for swipe in old where swipe !== active && !others.contains(where: { $0 === swipe }) { swipe.stopIcons() }
        closing = others
        if open !== active { open = active }
        self.held = held?.kind
    }

    private func known(_ row: LoomRustSwipe) -> RowSwipe? {
        guard !row.needsIcons || makeIcon == nil else { return nil }
        return ([open] + closing).lazy.compactMap { $0 }.first {
            $0.state.id == row.id && $0.direction == row.run.direction && $0.element?.parent != nil
        }
    }
}
#endif
