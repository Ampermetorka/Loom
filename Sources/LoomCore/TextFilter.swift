import CLoomBridge
import LoomBridge

public enum LoomTextFilter {
    public static func allows(_ pattern: String, _ replacement: String) -> Bool {
        admitted(replacement, by: pattern)?.utf8.elementsEqual(replacement.utf8) == true
    }

    public static func admitted(_ replacement: String, by pattern: String) -> String? {
        guard !pattern.isEmpty, !replacement.isEmpty else { return replacement }
        let bytes = Array(replacement.utf8), rules = Array(pattern.utf8)
        guard let kept = try? loom_field_edit(bytes, bytes.count, rules, rules.count).bytes() else { return nil }
        let text = String(decoding: kept, as: UTF8.self)
        return text == replacement || letters(text) == letters(replacement) ? replacement : text
    }

    private static func letters(_ text: String) -> String { text.filter { !$0.isNewline } }
}
