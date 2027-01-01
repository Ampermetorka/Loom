import CLoomBridge
import Foundation
import LoomBridge

extension LoomSyntax {
    public static func tokens(_ source: String) -> [LoomToken] {
        let bytes = Array(source.utf8)
        guard let words = try? loom_compiler_highlight(0, bytes, bytes.count).numbers(), words.count.isMultiple(of: 3) else { return [] }
        return stride(from: 0, to: words.count, by: 3).compactMap { at in
            LoomToken.Kind(rawValue: words[at]).map { LoomToken(kind: $0, range: NSRange(location: Int(words[at + 1]), length: Int(words[at + 2]))) }
        }
    }
}
