import Foundation
import LoomCore

enum SegmentsLayout {
    static func measure(_ e: Element, _ type: Typesetter, maxWidth: CGFloat) -> CGSize? {
        let options = LoomSegmentOption.read(e.style.steps)
        let face = type.palette.face(LoomSegmentsGeometry.titleFont(e.effectiveFont, compact: e.style.compact))
        let widths = options.map { LoomSegmentsGeometry.itemSize(text: type.line($0.title, face, Ink(0, 0, 0)).size, iconCount: $0.icons.count).width }
        return LoomSegmentsGeometry.size(e.style, labelWidths: widths, hasIcons: options.contains { !$0.icons.isEmpty }, maxWidth: maxWidth)
    }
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
