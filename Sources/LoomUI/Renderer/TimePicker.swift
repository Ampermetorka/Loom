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
