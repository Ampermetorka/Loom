#if LOOM_CAPTURE
import Foundation
import LoomCore
import LoomRenderer

enum ScreenPictureSet {
    struct Variant {
        let dark: Bool
        let wide: Bool
        let long: Bool
        let rtl: Bool

        var theme: String { dark ? "dark" : "light" }
        var width: String { wide ? "wide" : "narrow" }
        var text: String { long ? "long" : "normal" }
        var direction: String { rtl ? "rtl" : "ltr" }
        var size: CGSize { CGSize(width: wide ? 1080 : 380, height: 720) }

        func scenario(_ base: Scenario, document: Document) -> Scenario {
            var values = base
            values.theme = theme
            values.rightToLeft = rtl
            for slot in document.state {
                if let update = values.update.removeValue(forKey: slot.name) { values.state[slot.name] = update }
            }
            if long {
                for slot in document.state {
                    let before = values.state[slot.name] ?? slot.initial
                    let after = Self.stress(before, key: slot.name)
                    if before != after { values.state[slot.name] = after }
                }
                for (key, value) in values.update { values.update[key] = Self.stress(value, key: key) }
            }
            return values
        }

        static func longer(_ text: String) -> String {
            text.isEmpty ? text : text + " · Additional information and preferences for this item"
        }

        private static let labels: Set<String> = ["text", "title", "subtitle", "heading", "body", "caption", "label", "description", "placeholder", "name"]

        private static func stress(_ value: Value, key: String) -> Value {
            switch value {
            case let .string(text) where labels.contains(key.lowercased()) && !text.contains("://"):
                return .string(longer(text))
            case let .record(fields):
                var changed = fields
                for (field, child) in fields { changed[field] = Self.stress(child, key: field) }
                return .record(changed)
            case let .list(items): return .list(items.map { Self.stress($0, key: key) })
            default: return value
            }
        }
    }
}
#endif
