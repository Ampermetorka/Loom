import Foundation

public enum LoomToggleWrite: Equatable {
    case binding(Bool)
    case change(Bool)
    case tap
}

public enum LoomToggleDrag {
    public static func write(to element: Element, side: Bool, allowsChange: Bool = true) -> LoomToggleWrite {
        guard element.kind == .toggle, !element.style.disabled else { return .tap }
        if element.style.binding != nil { return .binding(side) }
        if allowsChange, element.style.onChange != nil { return .change(side) }
        return .tap
    }
}
