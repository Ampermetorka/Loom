import Foundation
import LoomCore
import LoomGeometry

public final class Look {
    enum Surface {
        case none
        case plain(Ink?, border: Double, Ink)
        case custom
    }

    let stamp: UInt32
    let palette: Int
    public let hidden: Bool
    let draws: Bool
    let surface: Surface
    let hasStateColor: Bool
    let hasMatrix: Bool
    var fieldContent: AnyObject?
    var digits: CodeDigits? { fieldContent as? CodeDigits }
    let scrollPath: LoomScrollPath?

    init(_ e: Element, _ palette: Palette, _ generation: Int) {
        let s = e.style
        stamp = e.styleStamp
        self.palette = generation
        hidden = s.hidden
        draws = Self.draws(e.kind)
        surface = Self.surface(e, palette)
        hasMatrix = LoomTransform3D(e) != nil
        scrollPath = LoomScrollPath(e)
        hasStateColor = s.pressColor != nil || s.hoverColor != nil
    }

    static func opacity(_ e: Element) -> Double { Double(e.style.opacity) * (e.kind == .segments && e.style.disabled ? Double(LoomSegmentsInks.disabledOpacity) : 1) }

    static func draws(_ kind: NodeKind) -> Bool {
        switch kind {
        case .vstack, .hstack, .zstack, .spacer, .button, .scroll, .hscroll, .list, .hlist, .grid, .wrap, .fits, .rect, .circle, .conditional, .forEach, .group, .bind: return false
        default: return true
        }
    }

    private static func surface(_ e: Element, _ palette: Palette) -> Surface {
        let s = e.style, isPlain = LoomShadowPlan(s) == nil && s.gradient.isNull && s.borderSides.isNull && s.dash.isNull
        let maskAbsent = s.mask.isNull || s.mask.asString?.isEmpty == true
        guard isPlain, s.ripple == nil, ![.textField, .searchField, .segments].contains(e.kind),
              s.pathData.isEmpty, s.backdrop.isNull, maskAbsent, s.shader.isNull, s.alphaMorphology.isNull else { return .custom }
        let ink: Ink?
        switch e.kind {
        case .circle, .rect: ink = palette.ink(s.background ?? s.foreground)
        case .divider, .slider, .progress, .toggle, .stepSlider, .radialProgress: ink = nil
        default: ink = palette.ink(s.background)
        }
        let border = Double(s.borderWidth)
        if ink == nil, border <= 0 { return .none }
        return .plain(ink, border: border, border > 0 ? palette.ink(s.borderColor, "separator") : .clear)
    }
}
