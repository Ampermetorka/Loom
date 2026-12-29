import Foundation
import LoomCore

private final class LoomDocumentSymbolCache {
    private let lock = NSLock()
    private var entry: (symbols: DocumentSymbols, tokens: CompletionTokenSnapshot)?
    private var memberEntry: (probe: String, offset: Int, result: TypeCompletion)?

    func members(for probe: String, at offset: Int) -> TypeCompletion? {
        lock.lock()
        let cached = memberEntry
        lock.unlock()
        guard let cached, cached.offset == offset, LoomCompletion.identical(cached.probe, probe) else { return nil }
        return cached.result
    }

    func storeMembers(_ result: TypeCompletion, for probe: String, at offset: Int) {
        lock.lock()
        memberEntry = (probe, offset, result)
        lock.unlock()
    }

    func symbols(for source: String) -> DocumentSymbols? {
        lock.lock()
        defer { lock.unlock() }

        if let entry, LoomCompletion.identical(entry.symbols.source, source) { return entry.symbols }
        let tokens = CompletionTokenSnapshot.scan(source, previousSource: entry?.symbols.source, previous: entry?.tokens)
        let symbols = DocumentSymbols.scan(source, tokens: tokens.tokens)
        entry = (symbols, tokens)
        return symbols
    }
}

public struct LoomCompletionData {
    private var documentSymbolCache: LoomDocumentSymbolCache?
    package var indexScope: LoomCompletionScope?

    public var prelude: String? {
        didSet { resetDocumentCache() }
    }
    public var colorTokens, fontStyles, images: [String]
    public var localizationKeys: [String]
    public var moduleResolver: LoomModuleResolver?
    public var sourceID: String? {
        didSet { resetDocumentCache() }
    }
    public var libraries: [LoomLibrary] = LoomLibraries.standard.libraries.values.sorted { $0.name < $1.name } {
        didSet { resetDocumentCache() }
    }
    public var trust: LoomTrust = .app {
        didSet { resetDocumentCache() }
    }
    public var grantedPermissions: Set<String>?
    public var pluginExtensionPoints: [LoomDocEntry] = []
    public var hints: LoomCompletionHints = LoomHostProfile.current.tooling.completion

    public init(prelude: String? = nil, colorTokens: [String] = [], fontStyles: [String] = [], images: [String] = [], localizationKeys: [String] = [], libraries: [LoomLibrary]? = nil, trust: LoomTrust = .app, grantedPermissions: Set<String>? = nil) {
        (self.prelude, self.colorTokens, self.fontStyles) = (prelude, colorTokens, fontStyles)
        (self.images, self.localizationKeys) = (images, localizationKeys)
        if let libraries { self.libraries = libraries }
        (self.trust, self.grantedPermissions) = (trust, grantedPermissions)
    }

    package var cachesDocumentSymbols: Bool { documentSymbolCache != nil }

    package mutating func enableDocumentSymbolCaching() {
        documentSymbolCache = LoomDocumentSymbolCache()
    }

    private mutating func resetDocumentCache() {
        if documentSymbolCache != nil { enableDocumentSymbolCaching() }
    }

    func typedMembers(for probe: String, at offset: Int, resolve: (_ resources: ((String) -> String?)?) -> TypeCompletion?) -> TypeCompletion? {
        guard let documentSymbolCache, moduleResolver == nil, probe.utf8.count <= LoomRuntimeLimits.sourceBytes else { return resolve(nil) }
        if let result = documentSymbolCache.members(for: probe, at: offset) { return result }
        var usedResource = false
        let result = resolve { _ in
            usedResource = true
            return nil
        }
        if let result, !usedResource { documentSymbolCache.storeMembers(result, for: probe, at: offset) }
        return result
    }

    func documentSymbols(for source: String) -> DocumentSymbols {
        documentSymbolCache?.symbols(for: source) ?? DocumentSymbols.scan(source)
    }


}

public enum LoomCompletion {
    public static func complete(_ source: String, cursor: Int, data: LoomCompletionData) -> (range: NSRange, items: [LoomCompletionItem]) {
        EditorRequest("complete", source, cursor, data)?.completion() ?? (NSRange(location: max(0, min(cursor, source.utf16.count)), length: 0), [])
    }

    package static func isIdentScalar(_ scalar: Unicode.Scalar) -> Bool {
        CharacterSet.alphanumerics.contains(scalar) || scalar == "_"
    }

    private enum CursorContext: UInt8 {
        case code
        case string
        case comment
    }

    private static func cursorContext(_ source: String, _ cursor: Int) -> CursorContext {
        var result = symbolQuery("context", [.string(source), .int(cursor)])
        return result.byte().flatMap(CursorContext.init(rawValue:)) ?? .code
    }

    struct CallContext {
        let callee: String, calleeStart: Int, isModifier: Bool
        let argIndex: Int, activeLabel: String?
    }

    private static func call(_ source: String, _ cursor: Int, _ command: String) -> CallContext? {
        var result = symbolQuery(command, [.string(source), .int(cursor)])
        guard let name = result.text(), let start = result.count(), let modifier = result.byte(),
              let index = result.count() else { return nil }
        return CallContext(callee: name, calleeStart: start, isModifier: modifier != 0, argIndex: index, activeLabel: result.optionalText())
    }
}

extension LoomCompletion {
    public static func signature(_ source: String, cursor: Int, data: LoomCompletionData) -> String? {
        let ns = source as NSString
        let cursor = max(0, min(cursor, ns.length))
        guard let ctx = call(source, cursor, "signature") else { return nil }
        let components = LoomSyntax.components(source) + (data.prelude.map { LoomSyntax.components($0) } ?? [])
        if let c = components.first(where: { $0.name == ctx.callee }) {
            return "\(c.name)(" + c.parameters.map { "\($0):" }.joined(separator: " ") + ")"
        }
        if let legacy = viewSignatures[ctx.callee] { return legacy }
        return signatureHelp(source, cursor: cursor, data: data)?.signature
    }

    public static func signatureHelp(_ source: String, cursor: Int, data: LoomCompletionData) -> LoomSignatureHelp? {
        guard let request = EditorRequest("signature", source, cursor, data) else { return nil }
        var input = request.reader
        guard let index = input.count(), let doc = request.entry(&input) else { return nil }
        return LoomSignatureHelp(name: doc.qualifiedName, signature: doc.signature, parameters: doc.parameters,
                                 activeParameter: Int(Int32(truncatingIfNeeded: index)), summary: doc.summary, doc: doc)
    }

    public static func documentation(_ source: String, at cursor: Int, data: LoomCompletionData) -> (range: NSRange, doc: LoomDocEntry)? {
        guard let request = EditorRequest("documentation", source, cursor, data) else { return nil }
        var input = request.reader
        guard let range = input.symbolRange(), let doc = request.entry(&input) else { return nil }
        return (range, doc)
    }

    public static func browserSections(source: String, data: LoomCompletionData, query: String = "", filter: LoomBrowserFilter = .all) -> [LoomBrowserSection] {
        var search = LoomBrowserSearch()
        return browserSections(source: source, data: data, query: query, filter: filter, search: &search)
    }

    package static func browserSections(source: String, data: LoomCompletionData, query: String, filter: LoomBrowserFilter, search: inout LoomBrowserSearch) -> [LoomBrowserSection] {
        let index = LoomCompletionIndex.shared(for: data)
        let symbols = data.documentSymbols(for: source)
        let documentEntries = filter == .all ? symbols.allDocEntries() : []
        let moduleEntries = filter == .all ? browserModuleEntries(source, data: data) : []
        return index.browserSections(trust: data.trust, importedLibraries: symbols.importedLibraries, documentEntries: documentEntries, moduleEntries: moduleEntries, pluginExtensionPoints: data.pluginExtensionPoints, query: query, filter: filter, search: &search)
    }

    static let viewSignatures: [String: String] = [
        "VStack": "VStack(spacing: alignment: .leading|.center|.trailing) { … }",
        "HStack": "HStack(spacing: alignment: .top|.center|.bottom) { … }",
        "ZStack": "ZStack(alignment:) { … }",
        "ScrollView": "ScrollView(.vertical|.horizontal, reveal: id) { … }",
        "Pager": "Pager(selection: $page) { pages } .onPage { position, animated }",
        "Text": "Text(\"string \\(expr)\") · Text { Span(\"a\").bold(); Span(\"b\").code() }",
        "Span": "Span(\"text\").bold() .italic() .code() .monospaced() .color(.token, opacity:) .background(.token, opacity:) .strikethrough() .underline() .spoiler() .emoji(\"id\") .image(\"icon.x\") .link(\"url\")",
        "Image": "Image(\"name\")",
        "Toggle": "Toggle(isOn: $slot)",
        "TextField": "TextField(\"placeholder\", text: $slot)",
        "SearchField": "SearchField(\"placeholder\", text: $slot)",
        "Slider": "Slider(value: $slot)",
        "StepSlider": "StepSlider(value: index, steps: [])",
        "Media": "Media(\"lottie:name\").frame(width: 120, height: 120)",
        "Chart": "Chart(type: .line|.area|.stackedArea|.bars|.stackedBars|.percent|.step|.pie, series: [...], x: [...], range: $range, visible: $visible)",
        "ChartPreview": "ChartPreview(type: .line, series: [...], x: [...], range: $range, visible: $visible)",
        "ChartLegend": "ChartLegend(series: [...], visible: $visible)",
        "Button": "Button(\"title\") { actions }",
        "l10n": "l10n(\"Localization.Key\")",
        "emit": "emit(\"event\", args…)",
        "padding": ".padding(n) · .padding(h: v: top: leading: bottom: trailing:)",
        "frame": ".frame(width: height: minWidth: minHeight: maxWidth: maxHeight:)",
        "font": ".font(.style) · .font(size, .weight)",
        "color": ".color(.token, opacity: 0…1) · .color(light: \"#…\", dark: \"#…\") · color(.token, opacity:)",
        "background": ".background(.token, opacity: 0…1) · .background(light: dark:)",
        "hsl": "hsl(hue°, saturation%, lightness%, alpha 0…1)",
        "darker": "darker(colour, amount 0…1 = 0.15)",
        "lighter": "lighter(colour, amount 0…1 = 0.15)",
        "mix": "mix(colourA, colourB, amount of B 0…1 = 0.5)",
        "cornerRadius": ".cornerRadius(n) · .cornerRadius(topLeading: topTrailing: bottomLeading: bottomTrailing:)",
        "margin": ".margin(n) · .margin(h: v: top: leading: bottom: trailing:)",
        "lineHeight": ".lineHeight(multiple) · .lineHeight(points:)",
        "border": ".border(.token, width) · .border(.token, top: bottom: leading: trailing:) · .border(.token, width, dash: [on, off])",
        "alignSelf": ".alignSelf(.leading|.center|.trailing|.top|.bottom)",
        "animation": ".animation(seconds)",
        "colorAnimation": ".colorAnimation(duration: s, curve: \"easeOut\", delay: d)",
        "contentTransition": ".contentTransition(\"push\"|\"pushUp\"|\"pushNumeric\"|\"fade\"|\"textMorph\"|\"stream\")",
        "placeholderLines": ".placeholderLines(0)",
        "contentType": ".contentType(\"password\")",
        "allow": ".allow(\"[0-9.,]\")",
        "rich": ".rich([\"entities\": [], \"transforms\": true])",
        "scale": ".scale(s) · .scale(x: sx, y: sy)",
        "transition": ".transition(.fade|.pop|.slide)",
    ]
}

extension LoomCompletionData {
    package func completionEdit(for item: LoomCompletionItem, in source: String, prefix: NSRange) -> (NSRange, String) {
        let original = (prefix, item.insert)
        guard prefix.location >= 0, prefix.length >= 0, prefix.location <= source.utf16.count - prefix.length,
              let doc = documentSymbols(for: source).document else { return original }
        let args: [Value] = [.int(prefix.location), .int(NSMaxRange(prefix)), .string(item.label), .string(item.insert),
                             .string(item.kind.rawValue), .bool(item.retriggerCompletion)]
        var input = symbolQuery("edit", args, in: doc)
        guard let range = input.symbolRange(), let insert = input.text() else { return original }
        return (range, insert)
    }
}

extension LoomCompletion {
    package static func imports(_ library: String, in source: String) -> Bool {
        guard source.contains("import") else { return false }
        let tokens = LoomSyntax.lexed(source).tokens
        return DocumentSymbols.scan(source, tokens: tokens).importedLibraries.contains(library)
    }

    public static func isInString(_ source: String, at cursor: Int) -> Bool {
        cursorContext(source, max(0, min(cursor, source.utf16.count))) == .string
    }

    static func identical(_ a: String, _ b: String) -> Bool {
        #if canImport(ObjectiveC)
        return LoomCompiler.identicalSource(a, b)
        #else
        return LoomText.identical(a, b)
        #endif
    }
}
