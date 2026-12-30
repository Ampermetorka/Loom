extension LoomSpellingWord {
    public static func finished(in letters: [UInt16]) -> (word: LoomSpellingWord, startsSentence: Bool)? { SpellingReading(letters, in: letters.count ..< letters.count).finished }
}

extension LoomSpellingChecker {
    public func correction(for word: LoomSpellingWord, startsSentence: Bool, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping (String?) -> Void) {
        guard word.mayChange(startsSentence: startsSentence) else { return done(nil) }
        guesses(for: word.text, limit: 8, isWanted: isWanted) { done($0.correction) }
    }
}
