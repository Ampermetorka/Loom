import CLoomBridge
import Foundation
import LoomCore

extension TextEditorLines {
    func drawing(in area: CGRect, scale: CGFloat, size: CGSize? = nil) -> LoomHostTextLayout? {
        guard var reader = drawingReader(in: area, scale: scale), let height = reader.double() else { return nil }
        let pieces = reader.items(minimum: 28) { reader -> (LoomShapedLine, CGPoint)? in
            guard let range = reader.range(), let origin = reader.point(), let letters = reader.items(minimum: 27, { LoomPlacedGlyph(&$0) }) else { return nil }
            return (line(range, letters), origin)
        }
        let fills = reader.items(minimum: 36) { reader -> (rect: CGRect, color: LoomColor)? in
            guard let character = reader.count(), let rect = reader.rect() else { return nil }
            return (rect, LoomTypesetter.color(storage.attribute(.foregroundColor, at: character, effectiveRange: nil)) ?? .black)
        }
        guard let pieces, let fills, !pieces.isEmpty else { return nil }
        return LoomHostTextLayout(lines: pieces.map(\.0), origins: pieces.map(\.1), size: size ?? CGSize(width: used.maxX, height: used.maxY), lineHeight: CGFloat(height),
                                  string: text.string, paletteIdentity: 0, supported: true, fills: fills)?.withFixedColors()
    }

    #if canImport(AppKit) && canImport(CoreText)
    private func line(_ range: NSRange, _: [LoomPlacedGlyph]) -> LoomShapedLine {
        let part = NSMutableAttributedString(string: characters.substring(with: range))
        storage.enumerateAttributes(in: range, options: []) { fields, run, _ in
            var kept: [NSAttributedString.Key: Any] = [:]
            for key in [NSAttributedString.Key.font, .kern, .underlineStyle, .strikethroughStyle] { kept[key] = fields[key] }
            kept[LoomCoreTextBackend.colorKey] = LoomTypesetter.color(fields[.foregroundColor])
            if let item = fields[.attachment] as? TextEditorInlineItem { kept[LoomTypesetter.spacerKey] = LoomTypesetter.field(item.box(in: fields).spacer) }
            part.setAttributes(kept, range: NSRange(location: run.location - range.location, length: run.length))
        }
        for ink in inks.runs {
            let run = NSIntersectionRange(ink.range, range)
            if run.length > 0 { part.addAttribute(LoomCoreTextBackend.colorKey, value: ink.value, range: NSRange(location: run.location - range.location, length: run.length)) }
        }
        return LoomTypesetter.line(part)
    }
    #else
    private func line(_ range: NSRange, _ letters: [LoomPlacedGlyph]) -> LoomShapedLine {
        var letters = letters, styles: [LoomClusterStyle] = [], fields: [NSAttributedString.Key: Any] = [:], reach = NSRange(location: 0, length: 0), ink: LoomColor?
        for index in letters.indices {
            let isToken = letters[index].isToken, at = isToken ? range.location : letters[index].location
            let color = inks.runs.isEmpty ? nil : inks.run(at: at)?.value, isInside = !isToken && NSLocationInRange(at, reach)
            if !isInside { fields = storage.attributes(at: at, effectiveRange: &reach) }
            if !isInside || color != ink {
                var style = LoomTypesetter.style(fields, color: color ?? LoomTypesetter.color(fields[.foregroundColor]), font: styles.last?.font)
                if !isToken { style.attachment = (fields[.attachment] as? TextEditorInlineItem).map { $0.box(in: fields).spacer.width } }
                styles.append(style)
                ink = color
            }
            if isToken { reach.length = 0 }
            letters[index].style = styles.count - 1
        }
        return LoomClusterLine(letters, range: range, styles: styles)
    }
    #endif
}

private extension LoomPlacedGlyph {
    init?(_ reader: inout LoomRustReader) {
        guard let location = reader.count(), let length = reader.count(), let x = reader.double(), let advance = reader.double(),
              let isRightToLeft = reader.flag(), let isToken = reader.flag(), let hasColor = reader.flag() else { return nil }
        self.init(location: location, length: length, style: 0, logical: 0, x: x, advance: advance, isRightToLeft: isRightToLeft, isToken: isToken, hasColor: hasColor)
    }
}

extension InlineAttachmentBox {
    var spacer: LoomTextSpacer {
        let drop = baselineOffset.rounded(.up)
        return LoomTextSpacer(width: size.width.rounded(.down), ascent: size.height.rounded(.down) - drop, descent: drop)
    }
}
