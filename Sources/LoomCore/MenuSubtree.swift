import CLoomBridge
import Foundation

package struct LoomMenuSizing {
    package static let screenMargin: CGFloat = 200
    package let scrolls: Bool, size: CGSize

    package static func widthLimit(screenWidth: CGFloat, minWidth: CGFloat) -> CGFloat? {
        let width = loom_menu_width(screenWidth, minWidth)
        return width.isNaN ? nil : CGFloat(width)
    }

    package init(natural: CGSize, minWidth: CGFloat, maxHeight: CGFloat, screenHeight: CGFloat, screenWidth: CGFloat, entries: [LoomMenuEntry]) {
        let limits = entries.compactMap(\.menuHeightLimit).map { Double($0) }
        let result = loom_menu_size(natural.width, natural.height, minWidth, maxHeight, screenWidth, screenHeight, limits, limits.count)
        (size, scrolls) = (CGSize(width: result.width, height: result.height), result.scrolls)
    }
}

public enum LoomMenuSubtree {
    public static let minWidth: CGFloat = 100, clickMaxHeight: CGFloat = 600, hoverMaxHeight: CGFloat = 288
    public static let cornerRadius: CGFloat = 12, submenuAppearScale: CGFloat = 0.55

    public enum SubmenuFocus { case pointer, keyboard }
    public enum Activation: Equatable { case ignore, pick, submenu(SubmenuFocus) }

    public static func activation(_ entry: LoomMenuEntry, byMouse: Bool) -> Activation {
        switch loom_menu_activate(entry.menuFlags, byMouse) {
        case 1: return .pick
        case 2: return .submenu(.pointer)
        case 3: return .submenu(.keyboard)
        default: return .ignore
        }
    }

    package static func replaceSubmenu(_ list: inout [LoomMenuEntry], source: AnyObject, with entries: [LoomMenuEntry]) -> Bool {
        var found = false
        for index in list.indices {
            if list[index].source === source {
                list[index].submenu = entries
                found = true
            } else if !list[index].submenu.isEmpty, replaceSubmenu(&list[index].submenu, source: source, with: entries) {
                found = true
            }
        }
        return found
    }

    package static func path(levels: some Sequence<Int?>, row: Int) -> [Int] {
        levels.compactMap { $0 } + [row]
    }
}
