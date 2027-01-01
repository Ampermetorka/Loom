import Foundation
import LoomBridge
import LoomCore

public struct LoomCompletionData {
    private(set) var editor = LoomEditor()

    public var prelude: String? { didSet { forgetEditor() } }
    public var colorTokens: [String] { didSet { forgetEditor() } }
    public var fontStyles: [String] { didSet { forgetEditor() } }
    public var images: [String] { didSet { forgetEditor() } }
    public var localizationKeys: [String] { didSet { forgetEditor() } }
    public var moduleResolver: LoomModuleResolver? { didSet { forgetEditor() } }
    public var sourceID: String? { didSet { forgetEditor() } }
    public var libraries: [LoomLibrary] { didSet { forgetEditor() } }
    public var trust: LoomTrust = .app { didSet { forgetEditor() } }
    public var grantedPermissions: Set<String>? { didSet { forgetEditor() } }
    public var pluginExtensionPoints: [LoomDocEntry] = [] { didSet { forgetEditor() } }
    public var hints: LoomCompletionHints = LoomHostProfile.current.tooling.completion { didSet { forgetEditor() } }

    public init(prelude: String? = nil, colorTokens: [String] = [], fontStyles: [String] = [], images: [String] = [], localizationKeys: [String] = [], libraries: [LoomLibrary]? = nil, trust: LoomTrust = .app, grantedPermissions: Set<String>? = nil) {
        (self.prelude, self.colorTokens, self.fontStyles) = (prelude, colorTokens, fontStyles)
        (self.images, self.localizationKeys) = (images, localizationKeys)
        self.libraries = libraries ?? LoomLibraries.standard.libraries.values.sorted { $0.name < $1.name }
        (self.trust, self.grantedPermissions) = (trust, grantedPermissions)
    }

    package mutating func forgetEditor() { editor = LoomEditor() }

    package func completionEdit(for item: LoomCompletionItem, in _: String, prefix: NSRange) -> (NSRange, String) {
        item.edit.map { ($0.range, $0.text) } ?? (prefix, item.insert)
    }
}

public enum LoomFormatter {
    public static func format(_ source: String, indent: String = "    ") -> String {
        var answer = LoomCompletionData(libraries: []).ask(source, indent: indent)
        return answer?.text() ?? source
    }
}

public enum LoomCompletion {
    private static func clamped(_ cursor: Int, _ source: String) -> Int { max(0, min(cursor, source.utf16.count)) }

    public static func complete(_ source: String, cursor: Int, data: LoomCompletionData) -> (range: NSRange, items: [LoomCompletionItem]) {
        let at = clamped(cursor, source)
        guard var answer = data.ask(source, place: at),
              let range = answer.symbolRange(), let items = answer.items(minimum: 48, { $0.completionItem() }) else {
            return (NSRange(location: at, length: 0), [])
        }
        return (range, items)
    }

    public static func signature(_ source: String, cursor: Int, data: LoomCompletionData) -> String? {
        var answer = data.ask(source, call: clamped(cursor, source))
        return answer?.optionalText()
    }

    public static func signatureHelp(_ source: String, cursor: Int, data: LoomCompletionData) -> LoomSignatureHelp? {
        guard var input = data.ask(source, call: clamped(cursor, source)) else { return nil }
        _ = input.optionalText()
        guard input.byte() == 1, let active = input.count(), let doc = input.docEntry() else { return nil }
        return LoomSignatureHelp(name: doc.qualifiedName, signature: doc.signature, parameters: doc.parameters,
                                 activeParameter: Int(Int32(truncatingIfNeeded: active)), summary: doc.summary, doc: doc)
    }

    public static func documentation(_ source: String, at cursor: Int, data: LoomCompletionData) -> (range: NSRange, doc: LoomDocEntry)? {
        guard var input = data.ask(source, pointer: clamped(cursor, source)), input.byte() == 1, let range = input.symbolRange() else { return nil }
        return input.docEntry().map { (range, $0) }
    }

    public static func browserSections(source: String, data: LoomCompletionData, query: String = "", filter: LoomBrowserFilter = .all) -> [LoomBrowserSection] {
        var answer = data.ask(source, search: (query, filter))
        return answer?.items { input in
            guard let title = input.text() else { return nil }
            let library = input.optionalText()
            guard let imported = input.byte(), let items = input.items(minimum: 32, { $0.docEntry() }) else { return nil }
            return LoomBrowserSection(title: title, libraryName: library, imported: imported != 0, items: items)
        } ?? []
    }

    package static func componentNames(_ source: String) -> [String] {
        let sections = browserSections(source: source, data: LoomCompletionData(libraries: []))
        return sections.first { $0.title == "This Document" }?.items.filter { $0.kind == .component }.map(\.name) ?? []
    }
}
