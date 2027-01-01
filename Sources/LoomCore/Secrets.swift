import Foundation
import CLoomBridge

extension LoomRustSession {
    public static let redacted = "<redacted>"

    public var secretSlots: Set<Int> { document.secretSlots }

    public var secretSlotNames: Set<String> {
        Set(secretSlots.map { document.state[$0].name })
    }

    /// Fields that can hide their text: any, and one whose text no slot holds, so nobody can tell where it went.
    public var hiddenFields: (any: Bool, unbound: Bool) { (document.hasNode(LOOM_NODE_HIDES_TEXT), document.hasNode(LOOM_NODE_HIDES_LOOSE_TEXT)) }

    public func redactor() -> LoomRedactor { redactor(hidesTexts: hiddenFields.unbound) }

    /// A journal keeps earlier values too, which the text of now can't find.
    func journalRedactor() -> LoomRedactor { redactor(hidesTexts: hiddenFields.any) }

    private func redactor(hidesTexts: Bool) -> LoomRedactor {
        var names: Set<String> = []
        var secrets: [String] = []
        for slot in secretSlots {
            let name = document.state[slot].name
            names.insert(name)
            if case let .string(value)? = value(of: name), !value.isEmpty { secrets.append(value) }
        }
        return LoomRedactor(slots: names, secrets: secrets, hidesTexts: hidesTexts)
    }
}

public struct LoomRedactor {
    public let slots: Set<String>
    public let secrets: [String]
    var hidesTexts = false

    public func slot(_ name: String, _ value: Value) -> Value {
        guard slots.contains(name) else { return self.value(value) }
        if case let .string(s) = value, s.isEmpty { return value }
        return value == .null ? value : .string(LoomRustSession.redacted)
    }

    public func text(_ s: String) -> String {
        guard !s.isEmpty, !secrets.isEmpty else { return s }
        for secret in secrets where s == secret || ((secret.count >= 3 || secret.allSatisfy(\.isNumber)) && s.contains(secret)) {
            return LoomRustSession.redacted
        }
        return s
    }

    public func value(_ v: Value) -> Value {
        guard hidesTexts || !secrets.isEmpty else { return v }
        switch v {
        case let .string(s): return .string(hidesTexts && !s.isEmpty ? LoomRustSession.redacted : text(s))
        case let .list(l): return .list(l.map { value($0) })
        case let .record(r): return .record(LoomRecord(r.dictionary.mapValues { value($0) }))
        case let .spans(s): return !hidesTexts && text(s.string) == s.string ? v : .string(LoomRustSession.redacted)
        default: return v
        }
    }
}
