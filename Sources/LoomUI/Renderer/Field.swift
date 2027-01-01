import Foundation
import LoomCore

final class FieldTexts {
    enum Key: Hashable {
        case id(String)
        case secret(String)

        var name: String { switch self { case let .id(name), let .secret(name): return name } }
    }

    private var kept: [Key: String] = [:]
    private var told: [Key: String] = [:]

    static func key(_ e: Element) -> Key? {
        let s = e.style
        if !s.secretField.isEmpty { return .secret(s.secretField) }
        return s.binding == nil && s.onChange == nil && !s.id.isEmpty ? .id(s.id) : nil
    }

    static func value(_ text: String, for e: Element) -> String { e.kind == .codeField ? LoomCodeEntry.sanitized(text, limit: Field.limit(e)) : text }

    subscript(key: Key) -> String {
        get { told[key] ?? kept[key] ?? "" }
        set { (kept[key], told[key]) = (newValue, nil) }
    }

    func hear(_ text: String, from name: String) { told[.id(name)] = text }

    func forgetHidden(in screen: Screen) {
        guard !told.isEmpty else { return }
        screen.forEachVisibleField { if Field.secret($0) { told[.id($0.style.id)] = nil } }
    }

    func text(_ e: Element) -> String { Self.key(e).flatMap { told[$0] ?? kept[$0] } ?? e.style.text }

    func drafts(in screen: Screen) -> [Value] {
        forgetHidden(in: screen)
        guard !kept.isEmpty else { return [] }
        var drafts: [Value] = []
        screen.forEachVisibleField { e in
            guard !Field.secret(e), let key = Self.key(e), let text = kept[key] else { return }
            drafts.append(.list([.string(key.name), .string(text)]))
        }
        return drafts
    }

    var holdsSecret: Bool { kept.contains { key, text in if case .secret = key { !text.isEmpty } else { false } } }

}

enum Field {
    static let kinds: Set<NodeKind> = [.textField, .searchField, .tokenField, .codeField, .keyEntry]
    static func takes(_ e: Element) -> Bool { kinds.contains(e.kind) }
    static func takesKeys(_ e: Element) -> Bool { e.kind == .keyEntry || e.kind == .codeField }
    static func opens(_ e: Element) -> Bool { !e.style.disabled || takesKeys(e) }
    static func secret(_ e: Element) -> Bool { e.style.secure || !e.style.secretField.isEmpty }
    static func limit(_ e: Element) -> Int { e.kind == .codeField ? max(1, e.style.columns) : max(0, e.style.limit) }
    static func multiline(_ e: Element) -> Bool { e.kind == .textField && e.style.lineLimit > 1 }
}

extension Screen {
    public var alignsTextFieldsByWritingDirection: Bool {
        get { type.alignsTextFieldsByWritingDirection }
        set { type.alignsTextFieldsByWritingDirection = newValue }
    }
}
