#if canImport(AppKit) && canImport(CoreText)
import Foundation

struct TextDetails {
    struct Question: Hashable {
        let name: String
        let args: [KConstant]
        let style: LoomTextMeasure.StyleKey?
        let spans: LoomTextMeasure.StyleKey?

        init?(_ name: String, _ args: [Value], fonts: LoomTextFontProvider? = nil) {
            let source = args.first ?? .null, font = args.count > 1 ? args[1] : .null
            guard TextDetails.short.contains(name) || TextDetails.keeps(source) else { return nil }
            self.name = name
            self.args = args.map { KConstant(value: $0) }
            style = LoomTextMeasure.styleKey(font, fonts: fonts)
            spans = source.asList.flatMap { LoomTextMeasure.spanStyleIdentity($0, base: font, fonts: fonts) }
        }
    }

    static let short: Set<String> = ["text.measure", "text.size", "text.drawingSize", "text.font"]
    static let capacity = 1024
    static let recordLimit = 4096
    static let answerLimit = 256
    static let spanLimit = 32
    static let byteLimit = 1024

    private(set) var recent: [Question: Value] = [:]
    private(set) var earlier: [Question: Value] = [:]
    private(set) var records = 0

    static func keeps(_ source: Value) -> Bool {
        switch source {
        case .null, .bool, .int, .double: return true
        case let .string(text): return text.utf8.count <= byteLimit
        case let .list(spans): return spans.count <= spanLimit && spans.reduce(0) { $0 + LoomSpans.text($1).utf8.count } <= byteLimit
        default: return false
        }
    }

    mutating func answer(to question: Question) -> Value? {
        if let known = recent[question] { return known }
        guard let known = earlier[question] else { return nil }
        keep(known, for: question)
        return known
    }

    mutating func keep(_ answer: Value, for question: Question) {
        let count = answer.asList?.count ?? 1
        guard count <= Self.answerLimit else { return }
        if recent.count >= Self.capacity || records + count > Self.recordLimit { (earlier, recent, records) = (recent, [:], 0) }
        if recent.updateValue(answer, forKey: question) == nil { records += count }
    }
}
#endif
