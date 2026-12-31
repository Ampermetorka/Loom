#if canImport(AppKit) && canImport(CoreText)
import Foundation

struct TextDetails {
    struct Question: Hashable {
        let name: String
        let args: [KConstant]
        let fonts: Int?

        init?(_ name: String, _ args: [Value], fonts: Int? = nil) {
            guard TextDetails.short.contains(name) || TextDetails.keeps(args.first ?? .null) else { return nil }
            self.name = name
            self.args = args.map { KConstant(value: $0) }
            self.fonts = fonts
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

extension LoomTextMeasure.Question {
    func words(_ fonts: LoomTextFontProvider?) -> LoomTypesetter.Text {
        LoomTypesetter.Text(runs.map { LoomTypesetter.Run($0.text, font: LoomTextMeasure.font($0.font, fonts: fonts), kern: $0.font.kern) })
    }
}
#endif
