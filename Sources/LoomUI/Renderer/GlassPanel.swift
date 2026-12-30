import Foundation
import LoomCore

struct GlassPanel {
    let spec: LoomGlassSpecPolicy
    let fill: Ink
    let line: Ink?
    let frost: Backdrop

    init(_ backdrop: Value, _ palette: Palette, corner: Double = 0) {
        spec = LoomGlassSpecPolicy(backdrop, palette, corner: corner)
        let dark = spec.dark, own = spec.tint(in: palette), shown = own ?? palette.baseGlassTint(spec.appearance)?.opaque(Double(spec.tintAlpha))
        frost = spec.forceBlur ? Backdrop(blur: dark, tint: spec.customTint ? own ?? .clear : .clear) : Backdrop(glass: dark, tint: shown ?? .clear)
        let mixed = Ink(LoomBakedGlassKey.mix(spec, tint: shown?.channels, card: palette.ink(.token("card"), "card").channels))
        fill = GlassSetting.reducesTransparency ? mixed.opaque(1) : mixed
        line = !spec.border ? nil : dark ? Ink(1, 1, 1, 0.12) : Ink(0, 0, 0, 0.06)
    }

    static func covers(_ backdrop: Value) -> Bool {
        backdrop.asString == "glass" || backdrop.fields?["material"]?.text == "glass" || backdrop.fields?["tint"] != nil
    }

    func radii(_ own: Radii, in size: CGSize) -> Radii {
        own.isZero || spec.explicitRadius != nil ? Radii(Double(spec.radius)).clamped(size) : own
    }
}
