import Foundation
import LoomCore
import LoomGeometry

extension ElementStyle {
    var desktopBackdrop: Value {
        let value = backdrop
        if case let .record(fields) = value, fields["material"]?.asString == "variableBlur" || displacesBackdrop { return .null }
        return value
    }
}

public final class Look {
    enum Surface {
        case none
        case plain(Ink?, border: Double, Ink)
        case custom
    }

    final class Text {
        let width: CGFloat
        let ink: Ink?
        let content: Typesetter.Content
        let block: TextBlock

        init(_ e: Element, _ type: Typesetter, width: CGFloat, ink: Ink?) {
            self.width = width
            self.ink = ink
            let text = type.text(e, drawing: true, ink: ink)
            content = text.content
            block = type.block(e, text, width: width)
        }
    }

    let stamp: UInt32
    let palette: Int
    public let hidden: Bool
    let draws: Bool
    let surface: Surface
    let hasStateColor: Bool
    let hasMatrix: Bool
    private var text: Text?, session = 0
    private var textChanges = false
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

    func text(_ e: Element, _ type: Typesetter, width: CGFloat, ink: Ink? = nil, isGone: Bool = false) -> Text {
        if let text, isGone || !textChanges && text.width == width && text.ink == ink {
            type.keep(text.block)
            return text
        }
        let made = Text(e, type, width: width, ink: ink)
        (text, textChanges) = (made, made.content.marks.contains { $0.image != nil || $0.spoiler })
        return made
    }

    func forgetText() { text = nil }

    func follow(session: Int) {
        if self.session != session { (self.session, text) = (session, nil) }
    }
}
