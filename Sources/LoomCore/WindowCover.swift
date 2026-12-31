import LoomGeometry

public enum LoomWindowCover {
    public static func hides(_ area: CGRect, by e: Element, frame: (Element) -> CGRect, alpha: (ColorRef) -> CGFloat) -> Bool {
        let s = e.style
        guard !area.isEmpty, !s.hidden, s.opacity >= 1, s.cornerRadius <= 0, s.corners == .null, s.mask == .null, s.rotation == 0, s.scale == 1,
              frame(e).insetBy(dx: -0.5, dy: -0.5).contains(area) else { return false }
        if let color = s.background, alpha(color) >= 1 { return true }
        if case let .record(look) = s.backdrop, look["material"]?.text == LoomMaterialKind.ultraDark.rawValue { return true }
        return e.layoutChildren.contains { hides(area, by: $0, frame: frame, alpha: alpha) }
    }
}
