import Foundation

public enum LoomFocusedControlKey: Equatable {
    public static func canActivate(_ element: Element) -> Bool {
        ![.segments, .chart, .chartPreview, .chartLegend, .pieChart].contains(element.kind) && !(element.kind == .button && element.style.disabled)
    }

    public static func consumesWhenBusy(_ name: String) -> Bool { name == "left" || name == "right" }

    public static func scrollStep(for name: String, back: Bool, page: CGFloat, includesArrows: Bool = false) -> CGFloat? {
        switch name.lowercased() {
        case "pageup": return -page
        case "pagedown": return page
        case "space": return back ? -page : page
        case "home": return -.greatestFiniteMagnitude
        case "end": return .greatestFiniteMagnitude
        case "up" where includesArrows: return -40
        case "down" where includesArrows: return 40
        default: return nil
        }
    }
}
