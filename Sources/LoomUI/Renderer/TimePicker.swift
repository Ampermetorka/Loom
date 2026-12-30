import Foundation
import LoomCore

struct TimeLayout {
    typealias Piece = (block: TextBlock, frame: CGRect)
    let fields: [Piece]
    let colons: [Piece]
    private let frames: LoomTimePickerLayout?

    init(_ e: Element, _ type: Typesetter) {
        let face = Face(family: Palette.system, size: LoomTimePickerLayout.fontSize, weight: LoomTimePickerLayout.weight), ink = Ink(0, 0, 0)
        let digits = LoomTimeValue(e.style.markers).digits.map { type.line($0, face, ink) }, colon = type.line(":", face, ink)
        let padding = LoomTimePickerLayout.padding
        frames = LoomTimePickerLayout(size: e.frame.size, fields: digits.map { CGSize(width: $0.size.width + padding.width, height: $0.size.height + padding.height) }, separator: colon.size)
        fields = zip(digits, frames?.fields ?? []).map { ($0, $1) }
        colons = zip(digits.dropFirst(), frames?.separators ?? []).map { (colon, $1) }
    }

    func field(at point: CGPoint) -> Int? { frames?.field(at: point) }
}

final class TimeEntry {
    private(set) weak var element: Element?
    let session: UInt32
    private var state = LoomTimePickerState()

    init(_ element: Element, index: Int, session: UInt32) {
        self.element = element
        self.session = session
        sync(element)
        _ = state.beginFocus(at: index, enabled: enabled)
    }

    private var enabled: Bool { element?.style.disabled == false && element?.style.hidden == false }
    var index: Int? { state.focusedField }

    func sync(_ element: Element) { _ = state.show(LoomTimeValue(element.style.markers)) }

    func select(_ next: Int) { if enabled { _ = state.select(next) } }

    func key(_ name: String, back: Bool, busy: Bool) -> LoomTimePickerState.Key {
        state.press(name, shift: back, busy: busy, enabled: enabled)
    }

    func tabsOut(_ name: String, back: Bool) -> Bool { name == "tab" && state.tabsOut(forward: !back) }

    func type(_ text: String, busy: Bool) -> Value? {
        state.typeText(text, busy: busy, enabled: enabled)?.value
    }
}

extension Painter {
    func timePicker(_ e: Element, _ canvas: Canvas) {
        var c = canvas
        if e.style.disabled { c.alpha *= 0.5 }
        let layout = TimeLayout(e, type), active = timeEntry?.element === e ? timeEntry?.index : nil, colors = LoomTimePickerPalette(resolve: palette.ink)
        func draw(_ piece: TimeLayout.Piece, _ ink: Ink) {
            c.text(piece.block, x: Double(piece.frame.minX), y: Double(piece.frame.midY - piece.block.size.height / 2), width: Double(piece.frame.width), align: .center, tint: ink)
        }
        for (index, field) in layout.fields.enumerated() {
            if index == active { c.fill(field.frame, Radii(LoomTimePickerLayout.radius), colors.accent) }
            draw(field, index == active ? colors.selected : colors.text)
        }
        for colon in layout.colons { draw(colon, colors.separator) }
    }
}
