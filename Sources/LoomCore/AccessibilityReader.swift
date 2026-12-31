import CLoomBridge
import LoomBridge
import Foundation

public enum LoomAccessibilityRole: UInt8 {
    case button, checkBox, radioButton, toggle, staticText, link, image, slider, levelIndicator, progressIndicator, group, row, menuItem, tabGroup, textField, radioGroup, scrollBar, codeField, timePicker, tokens, scrollArea

    public init?(named name: String) { self.init(rawValue: Self.read(name).role) }
    private static func read(_ name: String) -> LoomSpokenRole { loom_access_role(Array(name.utf8.prefix(33)), name.utf8.prefix(33).count) }
    public static func isWithheld(_ role: String?, readsSensitive: @autoclosure () -> Bool) -> Bool {
        guard let role, !role.isEmpty else { return false }
        let found = read(role)
        return found.hidden || found.secret && !readsSensitive()
    }
    #if DEBUG
    package static var crossing: ((StaticString, String) -> Void)?
    #endif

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
