import Foundation
import LoomCompiler
import LoomCore
import LoomUI

struct CodeEditorInk: Equatable {
    let isDark: Bool

    func theme() -> LoomTheme {
        var colors = EditorDesignPalette.chromeColors(dark: isDark)
        colors["swatchBorder"] = isDark ? .init(0xFFFFFF, alpha: 0.35) : .init(0x000000, alpha: 0.22)
        return LoomTheme(colors: colors.mapValues(Self.color), isDark: isDark)
    }

    static func color(_ value: EditorDesignPalette.ColorValue) -> LoomColor { LoomTheme.rgb(value.hex, CGFloat(value.alpha)) }
}
