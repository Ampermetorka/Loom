import Foundation
import LoomCore

struct TimeLayout {
    typealias Piece = (block: TextBlock, frame: CGRect)
    let fields: [Piece]
    let colons: [Piece]

    init(_ e: Element, _ type: Typesetter) {
        let face = Face(family: Palette.system, size: LoomTimePickerLayout.fontSize, weight: LoomTimePickerLayout.weight), ink = Ink(0, 0, 0)
        let digits = LoomTimeValue(e.style.markers).digits.map { type.line($0, face, ink) }, colon = type.line(":", face, ink)
        let padding = LoomTimePickerLayout.padding
        let frames = LoomTimePickerLayout(size: e.frame.size, fields: digits.map { CGSize(width: $0.size.width + padding.width, height: $0.size.height + padding.height) }, separator: colon.size)
        fields = zip(digits, frames?.fields ?? []).map { ($0, $1) }
        colons = zip(digits.dropFirst(), frames?.separators ?? []).map { (colon, $1) }
    }
}

extension Painter {
    func timePicker(_ e: Element, _ canvas: Canvas) {
        var c = canvas
        if e.style.disabled { c.alpha *= 0.5 }
        let layout = TimeLayout(e, type), colors = LoomTimePickerPalette(resolve: palette.ink)
        func draw(_ piece: TimeLayout.Piece, _ ink: Ink) {
            c.text(piece.block, x: Double(piece.frame.minX), y: Double(piece.frame.midY - piece.block.size.height / 2), width: Double(piece.frame.width), align: .center, tint: ink)
        }
        for (index, field) in layout.fields.enumerated() {
            draw(field, colors.text)
        }
        for colon in layout.colons { draw(colon, colors.separator) }
    }
}
