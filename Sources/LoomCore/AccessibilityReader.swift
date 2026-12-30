import CLoomBridge
import LoomBridge
import Foundation

public typealias LoomAccessibilityText = (string: NSString, links: [(range: NSRange, target: String)])

public enum LoomAccessibilityRole: UInt8 {
    case button, checkBox, radioButton, toggle, staticText, link, image, slider, levelIndicator, progressIndicator, group, row, menuItem, tabGroup, textField, radioGroup, scrollBar, codeField, timePicker, tokens, scrollArea

    static func decoded(_ code: UInt8) -> Self? { Self(rawValue: code) }
    public init?(named name: String) {
        guard !name.isEmpty else { return nil }
        guard name.utf8.count <= 32, let role = Self.decoded(loom_access_named(Array(name.utf8), name.utf8.count)) else { return nil }
        self = role
    }

    private static func flags(_ name: String) -> UInt8 { name.isEmpty ? 0 : loom_access_flags(Array(name.utf8.prefix(33)), name.utf8.prefix(33).count) }
    public static func exposesNestedChildren(named name: String) -> Bool { flags(name) & 4 != 0 }
    public static func isWithheld(_ role: String?, readsSensitive: @autoclosure () -> Bool) -> Bool {
        let bits = flags(role ?? "")
        return bits == 1 || bits == 2 && !readsSensitive()
    }
    #if DEBUG
    package static var crossing: ((StaticString, String) -> Void)?
    #endif

    public static func clippedFrame(_ frame: CGRect, visible: CGRect, clipped: Bool, includesOffscreen: Bool, trusted: Bool) -> CGRect {
        let choice = loom_access_shown_frame(clipped, includesOffscreen, trusted, !visible.isNull && !visible.isEmpty)
        return choice == 1 ? frame : choice == 2 ? visible : .zero
    }

    public var holdsState: Bool { self == .checkBox || self == .radioButton || self == .toggle }
}

package enum LoomAccessibilityValue: Equatable {
    case text(String), number(Double), state(Bool)

    package static func whileBusy(_ value: Self?, loading: String) -> Self? {
        switch value {
        case .number, .state: return value
        case let .text(text) where !text.isEmpty: return .text(text + ", " + loading)
        case .text, nil: return .text(loading)
        }
    }
}

public extension Element {
    func singleLink(in content: @autoclosure () -> LoomAccessibilityText?) -> String? {
        guard style.onTap == nil, let text = content(), text.links.count == 1, let link = text.links.first,
              link.range.location >= 0, NSMaxRange(link.range) <= text.string.length else { return nil }
        let s = text.string as String
        return loom_access_single_link(Array(s.utf8), s.utf8.count, link.range.location, link.range.length) ? link.target : nil
    }
}
