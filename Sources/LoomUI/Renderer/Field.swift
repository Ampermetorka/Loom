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

public final class Field {
    public weak var element: Element?
    public var edit = LoomTextEdit()

    static let kinds: Set<NodeKind> = [.textField, .searchField, .tokenField, .codeField, .keyEntry]
    static func takes(_ e: Element) -> Bool { kinds.contains(e.kind) }
    static func takesKeys(_ e: Element) -> Bool { e.kind == .keyEntry || e.kind == .codeField }
    static func opens(_ e: Element) -> Bool { !e.style.disabled || takesKeys(e) }
    static func secret(_ e: Element) -> Bool { e.style.secure || !e.style.secretField.isEmpty }
    static func limit(_ e: Element) -> Int { e.kind == .codeField ? max(1, e.style.columns) : max(0, e.style.limit) }
    static func multiline(_ e: Element) -> Bool { e.kind == .textField && e.style.lineLimit > 1 }
    static func wraps(_ e: Element, empty: Bool) -> Bool { multiline(e) || empty && wrapsPlaceholder(e) }
    static func wrapsPlaceholder(_ e: Element) -> Bool { e.kind == .textField && e.style.placeholderLines != 1 && !e.style.placeholder.isEmpty }
    static let margin = 5.0
    static func sides(_ e: Element, _ type: Typesetter) -> (leading: CGFloat, trailing: CGFloat) {
        let hosted = e.kind == .textField && type.hostsTextFields
        let edge = e.kind == .textField && !multiline(e) ? type.textFieldInset + 2 : 10
        return (max(hosted ? 0 : edge, e.style.logicalPadding.leading), hosted ? 8 : edge)
    }

    static func ink(_ e: Element, _ palette: Palette) -> Ink {
        palette.ink(e.effectiveForeground, "text").faded(e.kind == .textField && e.style.disabled ? 0.5 : 1)
    }

    static func prefix(_ e: Element) -> String { affix(e, e.style.prefix) }
    static func suffix(_ e: Element) -> String { affix(e, e.style.suffix) }

    private static func affix(_ e: Element, _ text: String) -> String {
        guard e.kind == .textField, !e.style.secure else { return "" }
        return multiline(e) ? text : LoomSingleLine.flattened(text)
    }

    static func block(_ e: Element, _ type: Typesetter, width: CGFloat, text: String? = nil) -> TextBlock {
        let s = e.style
        var shown = text ?? s.text
        if s.secure { shown = String(repeating: "•", count: shown.count) }
        shown = prefix(e) + shown
        let suffix = shown.isEmpty ? "" : suffix(e), hint = type.palette.ink(s.tint, "secondary")
        let ink = shown.isEmpty ? hint : ink(e, type.palette)
        let label = shown.isEmpty ? TokenList.hint(e) : shown, face = TokenList.face(e, type.palette)
        let wraps = wraps(e, empty: shown.isEmpty)
        let limit = !wraps ? 1 : !shown.isEmpty ? 0 : wrapsPlaceholder(e) ? s.placeholderLines : s.lineLimit
        var spans = [Span(text: label.isEmpty ? "\u{200b}" : label, face: face, ink: ink, kern: s.secure && !shown.isEmpty ? SecretDots(face).kern : 0)]
        if !suffix.isEmpty { spans.append(Span(text: suffix, face: face, ink: hint)) }
        return type.block(Typesetter.Key(spans: spans, width: wraps ? Double(max(1, width)) : .infinity, limit: limit, truncation: wraps ? .end : .clip,
                                         editing: multiline(e) && !shown.isEmpty, inField: e.kind == .textField))
    }
}

struct SecretDots {
    let kern: Double

    init(_ face: Face) {
        let boldness = (face.weight - 400) / 300
        kern = face.size * (0.159 + 0.03 * boldness)
    }
}

extension Screen {
    public var alignsTextFieldsByWritingDirection: Bool {
        get { type.alignsTextFieldsByWritingDirection }
        set { type.alignsTextFieldsByWritingDirection = newValue }
    }

    public var hostsTextFields: Bool {
        get { type.hostsTextFields }
        set { type.hostsTextFields = newValue }
    }
}
