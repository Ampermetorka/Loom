import Foundation
import LoomCore

#if LOOM_PORTABLE
package protocol LoomEditorPictureBackend: LoomTextPictureBackend {}

extension TextEditorLines {
    func drawing(in area: CGRect, scale: CGFloat, size: CGSize? = nil, live: Bool = false, showing: NSRange? = nil) -> LoomHostTextLayout? {
        let bounds = used
        guard let editor, !bounds.isNull, storage.length > 0, area.minY < bounds.maxY, area.maxY > bounds.minY else { return nil }
        let size = size ?? CGSize(width: bounds.maxX, height: bounds.maxY)
        var inks = inks, underlines = underlines
        if let showing, showing != whole {
            for hidden in [NSRange(location: 0, length: showing.location), NSRange(location: NSMaxRange(showing), length: storage.length - NSMaxRange(showing))] {
                inks.set(.clear, in: hidden)
                underlines.clear(hidden)
            }
        }
        if !live, let backend = LoomPictureBackends.current, !(backend is LoomEditorPictureBackend) {
            return shaped(size: size, in: area, scale: scale, inks: inks, underlines: underlines)
        }
        let marks = underlines.runs.map { Value.list([.int($0.range.location), .int(NSMaxRange($0.range)), .bool($0.value == .clause)]) }
        let colors = inks.runs.compactMap { run -> Value? in
            guard let rgba = run.value.srgbComponents else { return nil }
            return .list([.int(run.range.location), .int(NSMaxRange(run.range)), .list((0..<4).map { .double(min(1, max(0, rgba[$0]))) })])
        }
        var layout = LoomHostTextLayout(lines: [], origins: [], size: size, lineHeight: typedHeight,
                                        string: text.string, paletteIdentity: 0, supported: true)?.withFixedColors()
        layout?.editor = (editor.id, live ? nil : editor, area, scale, marks, colors)
        return layout
    }
}
#endif
