import CLoomBridge
import LoomBridge

public final class LoomSpellingDictionary: Sendable {
    private let object: LoomBridgeObject
    public let wordCount: Int

    var id: UInt64 { object.id }

    public init?(affixes: [UInt8], words source: [UInt8]) {
        let answer = loom_spelling_open(affixes, affixes.count, source, source.count)
        guard let object = try? LoomBridgeObject(answer) else { return nil }
        self.object = object
        wordCount = answer.length
    }

    static func read(_ answer: LoomBridgeAnswer) -> [UInt8]? {
        guard answer.state == LOOM_BRIDGE_DONE else { return nil }
        guard answer.id != 0 else { return [] }
        return try? answer.bytes()
    }

    static func pack(_ words: some Collection<String>, counted: Bool = false) -> [UInt16] {
        var out: [UInt16] = counted ? [UInt16(truncatingIfNeeded: words.count), UInt16(truncatingIfNeeded: words.count >> 16)] : []
        out.reserveCapacity(words.count * 10 + 2)
        for word in words {
            let units = word.utf16, count = UInt32(units.count)
            out.append(UInt16(truncatingIfNeeded: count))
            out.append(UInt16(truncatingIfNeeded: count >> 16))
            out.append(contentsOf: units)
        }
        return out
    }
}
