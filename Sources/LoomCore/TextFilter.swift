public enum LoomTextFilter {
    public static func allows(_ pattern: String, _ replacement: String) -> Bool {
        admitted(replacement, by: pattern)?.utf8.elementsEqual(replacement.utf8) == true
    }

    public static func admitted(_ replacement: String, by pattern: String) -> String? {
        guard !pattern.isEmpty, !replacement.isEmpty else { return replacement }
        var edit = LoomTextEdit(multiline: true)
        edit.allow = pattern
        guard edit.replace(with: replacement) else { return nil }
        let isSame = edit.text == replacement || letters(edit.text) == letters(replacement)
        return isSame ? replacement : edit.text
    }

    private static func letters(_ text: String) -> String { text.filter { !$0.isNewline } }
}
