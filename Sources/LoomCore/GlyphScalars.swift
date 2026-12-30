public enum LoomGlyphScalars {
    public static let maxPerScene = 64
    public static let maxScanned = 256

    public static let blocks: [(name: String, range: ClosedRange<UInt32>)] = [
        ("Latin-1", 0x00A1...0x00AC),
        ("Latin-1", 0x00AE...0x00FF),
        ("punctuation", 0x2010...0x2027),
        ("punctuation", 0x2030...0x205E),
        ("currency", 0x20A0...0x20C0),
        ("letterlike symbols", 0x2100...0x214F),
        ("arrows", 0x2190...0x21FF),
        ("math operators", 0x2200...0x22FF),
        ("box drawing", 0x2500...0x257F),
        ("block elements", 0x2580...0x259F),
        ("geometric shapes", 0x25A0...0x25FF),
        ("miscellaneous symbols", 0x2600...0x26FF),
        ("dingbats", 0x2700...0x27BF),
        ("braille", 0x2800...0x28FF),
    ]

    public static func isASCII(_ value: UInt32) -> Bool { value >= 32 && value < 127 }

    public static func allowed(_ value: UInt32) -> Bool {
        guard value >= 0xA1, value <= 0x28FF else { return false }
        for block in blocks where block.range.contains(value) { return true }
        return false
    }

    public static var summary: String {
        var names: [String] = []
        for block in blocks where !names.contains(block.name) { names.append(block.name) }
        return "ASCII or Unicode symbols (" + names.joined(separator: ", ") + ")"
    }

    public static func extended(in s: String) -> [UInt32] {
        var out: [UInt32] = []
        var scanned = 0
        for scalar in s.unicodeScalars {
            scanned += 1
            if scanned > maxScanned { break }
            let v = scalar.value
            if allowed(v) && !out.contains(v) { out.append(v) }
        }
        return out
    }
}
