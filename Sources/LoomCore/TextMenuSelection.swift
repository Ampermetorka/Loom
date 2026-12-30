import CLoomBridge

public enum LoomTextMenuKind: Equatable {
    case anywhere, linksOrSelection

    public static func of(_ element: Element, hasLinks: () -> Bool) -> Self? {
        func inheritsLink() -> Bool {
            guard hasLinks() else { return false }
            var parent = element.parent
            while let current = parent { if current.style.onLink != nil { return true }; parent = current.parent }
            return false
        }
        let local = element.style.onLink != nil
        let kind = loom_text_menu_kind(element.kind == .text, element.style.hidden, local, !local && element.kind == .text && !element.style.hidden && inheritsLink(), element.style.selectable)
        return kind == 1 ? .anywhere : kind == 2 ? .linksOrSelection : nil
    }
}
