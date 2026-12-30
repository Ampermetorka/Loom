import Foundation
import LoomCore

#if LOOM_PORTABLE
extension TextEditorLines {
    func drawing(in area: CGRect, scale: CGFloat, size: CGSize? = nil, live: Bool = false) -> LoomHostTextLayout? {
        let bounds = used
        guard let editor, !bounds.isNull, storage.length > 0, area.minY < bounds.maxY, area.maxY > bounds.minY else { return nil }
        let marks = underlines.runs.map { Value.list([.int($0.range.location), .int(NSMaxRange($0.range)), .bool($0.value == .clause)]) }
        let colors = inks.runs.compactMap { run -> Value? in
            guard let rgba = run.value.srgbComponents else { return nil }
            return .list([.int(run.range.location), .int(NSMaxRange(run.range)), .list((0..<4).map { .double(min(1, max(0, rgba[$0]))) })])
        }
        var layout = LoomHostTextLayout(lines: [], origins: [], size: size ?? CGSize(width: bounds.maxX, height: bounds.maxY), lineHeight: typedHeight,
                                        string: text.string, paletteIdentity: 0, supported: true)?.withFixedColors()
        layout?.editor = (editor.id, live ? nil : editor, area, scale, marks, colors)
        return layout
    }
}
#endif
