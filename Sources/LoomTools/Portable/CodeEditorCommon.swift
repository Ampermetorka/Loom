import Foundation
import LoomCompiler

public struct LoomCodeDiagnostic: Equatable {
    public let line: Int
    public let column: Int
    public let message: String
    public let isError: Bool

    public init(line: Int, column: Int, message: String, isError: Bool = true) {
        self.line = line
        self.column = column
        self.message = message
        self.isError = isError
    }
}

struct CodeCompletionSource {
    var data = LoomCompletionData() {
        didSet {
            libraryNames = Set(data.libraries.map(\.name))
        }
    }
    var jsonItems: [LoomCompletionItem] = []
    private(set) var libraryNames: Set<String> = []

    mutating func forgetScope() { data.forgetEditor() }
}

extension LoomCodeEditorView {
    public enum Language: String {
        case loom, json, plain
    }

    public var completion: LoomCompletionData {
        get { completionSource.data }
        set {
            completionSource.data = newValue
            completionChanged()
        }
    }

    public var jsonCompletions: [LoomCompletionItem] {
        get { completionSource.jsonItems }
        set {
            completionSource.jsonItems = newValue
            completionChanged()
        }
    }

    var indexedCompletion: LoomCompletionData { completion }

    public func completions(_ text: String, cursor: Int) -> (range: NSRange, items: [LoomCompletionItem]) {
        guard language == .loom else { return (NSRange(location: cursor, length: 0), []) }
        let result = LoomCompletion.complete(text, cursor: cursor, data: indexedCompletion)
        return (result.range, result.items)
    }

    public static func changedLines(from old: String, to new: String) -> Set<Int> { CodeLineChanges.lines(from: old, to: new) }
}
