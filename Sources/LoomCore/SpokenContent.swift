import Foundation

public enum LoomSpokenContent {
    public static func recite(_ text: String, _ nonce: UInt64, _ secrets: [UInt32: String]) -> String {
        let opening = "\u{E000}\(nonce)."
        var pieces = text.components(separatedBy: opening)
        var said = pieces.removeFirst()
        for piece in pieces {
            let rest = piece.unicodeScalars
            if let end = rest.firstIndex(of: "\u{E001}"), let index = UInt32(String(rest[..<end])) {
                said += (secrets[index] ?? "") + String(rest[rest.index(after: end)...])
            } else {
                said += opening + piece
            }
        }
        return said
    }
}
