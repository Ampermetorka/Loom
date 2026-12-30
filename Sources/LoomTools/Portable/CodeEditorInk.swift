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

    static func color(_ value: EditorDesignPalette.ColorValue) -> LoomColor {
        func part(_ shift: UInt32) -> CGFloat { CGFloat(value.hex >> shift & 255) / 255 }
        return LoomColor(red: part(16), green: part(8), blue: part(0), alpha: CGFloat(value.alpha))
    }

    static func hex(_ value: EditorDesignPalette.ColorValue, alpha: Double = 1) -> String { hex(value.hex, alpha: value.alpha * alpha) }

    static func hex(_ hex: UInt32, alpha: Double = 1) -> String {
        let bytes = [hex >> 16 & 255, hex >> 8 & 255, hex & 255] + (alpha >= 1 ? [] : [UInt32((alpha * 255).rounded())])
        return "#" + bytes.map { ($0 < 16 ? "0" : "") + String($0, radix: 16, uppercase: true) }.joined()
    }

    static func hex(red: Double, green: Double, blue: Double, alpha: Double = 1) -> String {
        func byte(_ part: Double) -> UInt32 { UInt32((min(1, max(0, part)) * 255).rounded()) }
        return hex(byte(red) << 16 | byte(green) << 8 | byte(blue), alpha: alpha)
    }
}
