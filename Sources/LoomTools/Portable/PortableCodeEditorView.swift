#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
import LoomNavigation
import LoomUI

public protocol LoomUndoing: AnyObject {
    var canUndo: Bool { get }
    var canRedo: Bool { get }
    func undo()
    func redo()
}

#if canImport(Darwin)
extension UndoManager: LoomUndoing {}
#endif

public final class LoomCodeEditorView: LoomHostView {
    private static let font = FontSpec(size: 12.5, weight: "regular", monospaced: true)
    private static let signatureFont = FontSpec(size: 11.5, monospaced: true)
    private static let hoverDelay = 0.22
    private static let maximumCompletions = 300
    private static let partLength = 1 << 18

    public var onChange: ((String) -> Void)?
    public var onSave: (() -> Void)?
    public weak var fallbackUndoManager: LoomUndoing?
    public private(set) var language: Language = .loom
    public private(set) var text = ""
    public var isEditable = true { didSet { if isEditable != oldValue { view.handle("allow", [.bool(isEditable)]) } } }
    public var changedLines: Set<Int> = [] { didSet { if changedLines != oldValue { view.handle("mark", [.list(changedLines.map(Value.int))]) } } }
    public var theme: LoomTheme? { didSet { wearTheme() } }

    let view: LoomView
    private(set) var isFocused = false
    var completionSource = CodeCompletionSource()
    private var ink = CodeEditorInk(isDark: false)
    private var offered: [LoomCompletionItem] = []
    private var isPassed = false
    private var hasRest = false
    private var pendingHover: DispatchWorkItem?
    private var keys: LoomEventMonitor?

    public required init(frame: CGRect) {
        view = LoomView(document: CodeEditorDocument.document, context: LoomUIContext(theme: ink.theme(), localize: { $0 }), frame: CGRect(origin: .zero, size: frame.size), trust: .app, rendersInitially: false)
        super.init(frame: frame)
        view.backgroundToken = "editorBg"
        view.onEmit = { [weak self] name, values in self?.receive(name, values) }
        addSubview(view)
        resize()
        view.handle("wear", [.bool(false), Self.colors(.light)])
    }

    deinit { pendingHover?.cancel() }

    static var advance: CGFloat {
        let width = LoomTextMetrics.width("0000000000", font: font) / 10
        return width > 0 ? width : 7.5
    }

    private static func colors(_ theme: LoomTheme) -> Value {
        .record(LoomRecord(theme.colors.compactMapValues { color in
            guard let parts = color.components, parts.count >= 3 else { return nil }
            return .list((parts + [1]).prefix(4).map { .double(Double($0)) })
        }))
    }

    private func resize() {
        view.handle("resize", [.double(Double(bounds.width)), .double(Double(bounds.height)), .double(Double(Self.advance))])
    }

    public override func frameSizeDidChange(from previous: CGSize) {
        super.frameSizeDidChange(from: previous)
        view.frame = bounds
        resize()
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil else {
            completionSource.forgetScope()
            keys = nil
            view.handle("leave")
            return
        }
        keys = LoomPortableInput.shared.monitor([.keyDown]) { [weak self] event in self?.takesShortcut(event) == true }
        wearTheme()
    }

    public func setText(_ text: String, language: Language) {
        guard text != self.text || language != self.language else { return }
        (self.text, self.language) = (text, language)
        if language != .loom { completionSource.forgetScope() }
        send("open", text, [.string(language.rawValue)])
    }

    private func send(_ name: String, _ text: String, _ values: [Value] = []) {
        var rest = text.unicodeScalars[...]
        repeat {
            let part = rest.prefix(Self.partLength)
            rest = rest[part.endIndex...]
            view.handle(name, [.string(String(part)), .bool(rest.isEmpty)] + values)
        } while !rest.isEmpty
    }

    public func setDiagnostics(_ diagnostics: [LoomCodeDiagnostic]) {
        view.handle("diagnose", [.list(diagnostics.map { ["line": .int($0.line), "column": .int($0.column), "message": .string($0.message), "isError": .bool($0.isError)] })])
    }

    public func reveal(line: Int, column: Int) {
        view.handle("reveal", [.int(line), .int(column)])
        focus()
    }

    public func focus() { focus("code") }

    private func focus(_ id: String) {
        view.updateNow()
        view.textInputResponder(id: id).map { _ = window?.makeFirstResponder($0) }
    }

    func completionChanged() { view.handle("know", [.list(completionSource.libraryNames.map(Value.string))]) }

    public func insert(_ template: String, importing library: String? = nil) {
        guard isEditable else { return }
        focus()
        if let library, !library.isEmpty { view.handle("bring", [.string(library)]) }
        send("insert", template)
    }

    public func tokens() -> [LoomCodeToken] { Self.classify(text, language: language, libraries: completionSource.libraryNames) }

    private func wearTheme() {
        let nearest = theme ?? sequence(first: superview) { $0?.superview }.lazy.compactMap { ($0 as? LoomView)?.theme }.first
        let next = CodeEditorInk(isDark: nearest?.isDark ?? false)
        guard next != ink || theme != nil else { return }
        ink = next
        view.theme = ink.theme()
        view.handle("wear", [.bool(ink.isDark), Self.colors(theme ?? (ink.isDark ? .dark : .light))])
    }

    private func takesShortcut(_ event: LoomInputEvent) -> Bool {
        guard isFocused, let window, event.eventWindow === window else { return false }
        isPassed = false
        view.handle("press", [.int(Int(event.keyCode)), event.eventModifiers.names, .bool(fallbackUndoManager != nil)])
        return !isPassed
    }

    private func receive(_ name: String, _ values: [Value]) {
        let first = values.first?.asInt ?? 0
        switch name {
        case "changed":
            let units = text.utf16
            let start = units.index(units.startIndex, offsetBy: first, limitedBy: units.endIndex) ?? units.endIndex
            let end = units.index(start, offsetBy: values[1].asInt ?? 0, limitedBy: units.endIndex) ?? units.endIndex
            text.replaceSubrange(start..<end, with: values[2].asString ?? "")
            let isFirst = !hasRest
            hasRest = values[3] == .bool(false)
            guard isFirst else { return }
            while hasRest, view.handle("rest") {}
            hasRest = false
            onChange?(text)
        case "scroll": view.scroll(id: values.first?.asString ?? "", toOffset: values.last?.asDouble ?? 0, animated: false)
        case "focus": focus(values.first?.asString ?? "")
        case "focused": isFocused = values.first == .bool(true)
        case "save": onSave?()
        case "undo": fallbackUndoManager?.undo()
        case "redo": fallbackUndoManager?.redo()
        case "pass":
            isPassed = true
            view.passEvent()
        case "hovered": hover(values.first?.asInt)
        case "complete":
            let (range, items) = completions(text, cursor: first)
            offered = Array(items.prefix(Self.maximumCompletions))
            view.handle("complete", [.int(first), values.last ?? .null, .int(range.location), .int(range.length), .list(offered.map(\.record))])
        case "choose" where offered.indices.contains(first):
            let item = offered[first], prefix = NSRange(location: values[1].asInt ?? 0, length: values[2].asInt ?? 0)
            let (range, insert) = language == .loom ? completion.completionEdit(for: item, in: text, prefix: prefix) : (prefix, item.insert)
            view.handle("choose", [.int(range.location), .int(range.length), .string(insert), .bool(item.retriggerCompletion)])
        case "sign":
            let help = LoomCompletion.signatureHelp(text, cursor: first, data: indexedCompletion)
            let width = help.map { LoomTextMetrics.width($0.popupRuns.map(\.text).joined(), font: Self.signatureFont) } ?? 0
            view.handle("sign", [.int(first), help?.record ?? .null, .double(Double(width))])
        default: break
        }
    }

    private func hover(_ offset: Int?) {
        pendingHover?.cancel()
        pendingHover = offset.map { offset in DispatchWorkItem { [weak self] in self?.showDocumentation(at: offset) } }
        pendingHover.map { DispatchQueue.main.asyncAfter(deadline: .now() + Self.hoverDelay, execute: $0) }
    }

    func showDocumentation(at offset: Int) {
        guard language == .loom, let (range, doc) = LoomCompletion.documentation(text, at: offset, data: indexedCompletion) else { return }
        view.handle("document", [.int(range.location), .int(range.length), doc.record])
    }
}

private func orNull(_ text: String?) -> Value { text.map(Value.string) ?? .null }

private extension LoomParameterDoc {
    var record: Value { ["name": .string(name), "type": orNull(type), "default": orNull(defaultValue), "optional": .bool(self.optional), "summary": orNull(summary)] }
}

private extension LoomDocEntry {
    var record: Value {
        ["name": .string(qualifiedName), "kind": .string(kind.rawValue), "signature": .string(signature), "parameters": .list(parameters.map(\.record)),
         "returns": orNull(returnType), "shape": orNull(returnShape), "access": orNull(access?.name), "permission": orNull(permission),
         "summary": .string(summary), "detail": .string(detail), "example": orNull(example)]
    }
}

private extension LoomCompletionItem {
    var record: Value {
        ["label": .string(label), "detail": .string(detail), "kind": .string(kind.rawValue), "summary": .string(summary), "access": orNull(access?.name),
         "permission": orNull(permission), "doc": doc?.record ?? .null]
    }
}

private extension LoomSignatureHelp {
    var record: Value {
        ["name": .string(name), "signature": .string(signature), "parameters": .list(parameters.map(\.record)), "active": .int(activeParameter),
         "summary": .string(summary), "returns": orNull(doc?.returnType)]
    }
}
#endif
