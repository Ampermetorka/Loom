public struct LoomPageChecking {
    public var isSpelling, isCorrection, isQuotes, isDashes, isReplacement: Bool

    public init(isSpelling: Bool, isCorrection: Bool, isQuotes: Bool, isDashes: Bool, isReplacement: Bool) {
        (self.isSpelling, self.isCorrection, self.isQuotes, self.isDashes, self.isReplacement) = (isSpelling, isCorrection, isQuotes, isDashes, isReplacement)
    }

    public static var app: (read: () -> LoomPageChecking, write: (LoomPageChecking) -> Void)?

    static let menu: [(title: String, action: String, isOn: WritableKeyPath<LoomPageChecking, Bool>)] = [
        ("Check Spelling While Typing", "toggleContinuousSpellChecking:", \.isSpelling),
        ("Correct Spelling Automatically", "toggleAutomaticSpellingCorrection:", \.isCorrection),
        ("Smart Quotes", "toggleAutomaticQuoteSubstitution:", \.isQuotes),
        ("Smart Dashes", "toggleAutomaticDashSubstitution:", \.isDashes),
        ("Text Replacement", "toggleAutomaticTextReplacement:", \.isReplacement),
    ]
}
