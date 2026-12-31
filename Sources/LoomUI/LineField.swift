import AppKit
import LoomCore
import LoomCoreAnimationCA

struct LoomTokenPerson: Equatable {
    let id: Int64
    let occurrence: Int
    let title: String
    let frame: CGRect
    let chosen: Bool
}

struct LoomTokenReply {
    var enabled = true, focused = false, showsPlaceholder = false, scrolls = false, open = false, shakes: UInt32 = 0
    var editor = CGRect.zero, visible = CGRect.zero, text = "", people: [LoomTokenPerson] = []

    init() {}

    init?(_ reply: inout LoomRustReader) {
        guard let flags = reply.byte(), let shakes = reply.integer(4), let editor = reply.rect(), let visible = reply.rect(),
              reply.double() != nil, let text = reply.text(), let count = reply.count() else { return nil }
        (enabled, focused, showsPlaceholder, scrolls, open) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0, flags & 8 != 0, flags & 16 != 0)
        (self.shakes, self.editor, self.visible, self.text) = (UInt32(shakes), editor, visible, text)
        var seen: [Int64: Int] = [:]
        for _ in 0..<count {
            guard let raw = reply.integer(8), let title = reply.text(), let frame = reply.rect(), let marks = reply.byte() else { return nil }
            let id = Int64(bitPattern: raw)
            people.append(LoomTokenPerson(id: id, occurrence: seen[id, default: 0], title: title, frame: frame, chosen: marks & 1 != 0))
            seen[id, default: 0] += 1
        }
    }
}

public final class LoomLineFieldControl: NSObject, LoomHostProvider, LoomFocusProvider, LoomHostFramedControl, NSTextViewDelegate {
    let input = LoomSingleLineEditor.make()
    private let editor = LoomSingleLineEditor()
    weak var view: LoomView?
    private weak var element: Element?
    private(set) var reply = LoomTokenReply()
    public private(set) var frame = CGRect.zero
    private var caret = LoomTokenCaret()
    private var inputClip: CALayer?
    private var spoken: [LoomTokenAccessibility] = []
    private var placeholder = ""
    private var sending = false, released = false
    private let isSearch: Bool
    private var selectionAnchor: Int?
    public var onSubmit: ((String) -> Void)?
    public var onCommand: ((Selector) -> Bool)?

    public var nativeHost: LoomHost { input }
    public var focusTarget: LoomFocusTarget? { input }
    private var holdsResponder: Bool { input.window?.firstResponder === input }

    init(_ element: Element) {
        self.element = element
        isSearch = element.kind == .searchField
        super.init()
        if isSearch {
            input.setAccessibilityRole(.textField)
            input.setAccessibilitySubrole(.searchField)
            input.isHidden = true
        }
        input.delegate = self
        input.font = .systemFont(ofSize: 13)
        input.textContainer?.widthTracksTextView = false
        input.clipsToBounds = true
        editor.onBecome = { [weak self] in
            self?.released = false
            self?.whenIdle { $0.joinPage() }
        }
        editor.onResign = { [weak self] in
            self?.released = self?.input.window != nil
            self?.whenIdle { $0.leavePage() }
        }
        editor.bind(input)
    }

    public func update(_ element: Element, theme: LoomTheme, animated: Bool) {
        self.element = element
        let color = theme.color(element.style.foreground, default: "text").native
        if input.textColor != color {
            input.textColor = color
            input.insertionPointColor = color
        }
        placeholder = element.style.placeholder
        let label = element.style.accessibilityLabel.isEmpty ? placeholder : element.style.accessibilityLabel
        if input.accessibilityLabel() != label { input.setAccessibilityLabel(label) }
        refresh()
        if released { DispatchQueue.main.async { [weak self] in self?.leavePage() } }
    }

    public func shake() {}

    public func slotChanged(_ frame: CGRect) {
        self.frame = frame
        place()
    }

    private func whenIdle(_ body: @escaping (LoomLineFieldControl) -> Void) {
        view?.rustPage?.whenIdle { [weak self] in
            if let self { body(self) }
        }
    }

    private var identity: Value? { element.flatMap { view?.rustPage?.identity(of: $0) } }

    private func ask() -> LoomTokenReply? {
        guard let identity, var reply = view?.rustPage?.observe([.string("tokenField"), identity]) else { return nil }
        return LoomTokenReply(&reply)
    }

    func refresh() {
        guard let next = ask() else { return }
        let last = reply
        reply = next
        input.isEditable = next.enabled
        input.isSelectable = next.enabled
        let edited = input.string != next.text && (!input.hasMarkedText() || isSearch && next.text.isEmpty)
        if edited {
            input.string = next.text
            alignQuery()
            input.setSelectedRange(NSRange(location: (next.text as NSString).length, length: 0))
        }
        input.setAccessibilityPlaceholderValue(next.showsPlaceholder ? placeholder : nil)
        if next.shakes > last.shakes { LoomModalMorph.systemBeep() }
        place()
        if edited || next.focused != last.focused { revealCaret() }
        if next.people.map(\.id) != last.people.map(\.id), let host = input.superview { NSAccessibility.post(element: host, notification: .layoutChanged) }
        hideIdleSearch()
        if !next.focused { released = false }
        guard !sending, let window = input.window else { return }
        if next.focused, next.enabled, !holdsResponder, !released, view?.isPassivePreview == false {
            window.makeFirstResponder(input)
        } else if !next.focused || !next.enabled, holdsResponder {
            window.makeFirstResponder(nil)
            hideIdleSearch()
        }
    }

    private func hideIdleSearch() {
        let hidden = isSearch && !reply.open
        if input.isHidden != hidden, !hidden || !holdsResponder { input.isHidden = hidden }
    }

    private func alignQuery() {
        guard isSearch, !input.hasMarkedText(), let text = input.textStorage else { return }
        LoomWritingDirection.alignParagraphs(text, around: NSRange(location: 0, length: text.length))
    }

    private func send(_ body: (LoomView) -> Void) {
        guard let view else { return }
        let was = sending
        sending = true
        view.flushingNativeChange { body(view) }
        sending = was
    }

    private func joinPage() { if holdsResponder { join() } }
    private func leavePage() { if !holdsResponder { leave() } }

    private func join() {
        guard let identity else { return }
        if ask()?.focused == false { focus([.int(16), identity, .int(0)]) }
        refresh()
    }

    private func leave() {
        guard ask()?.focused == true else { return }
        focus([.int(16), .int(-1)])
        refresh()
    }

    private func focus(_ event: [Value]) {
        send { view in
            view.rustPage?.type(event)
            view.rustPage?.drawAgain()
        }
    }

    private func write() {
        guard input.string != reply.text, let element, let field = view?.rustPage?.inputLayer(element)?.editor else { return }
        reply.text = input.string
        send { view in
            _ = view.runtime.pageSession?.accept([.string("writeField"), field, .string(input.string)])
            view.rustPage?.drawAgain()
        }
        if isSearch { refresh() }
    }

    private func step(_ code: Int) -> Bool {
        let selection = input.selectedRange()
        var handled = false
        send { view in
            view.rustPage?.type([.int(18), .int(selection.location), .int(NSMaxRange(selection))])
            var reply = view.rustPage?.type([.int(11), .int(code), .null, .int(0)], documentAsked: true)
            handled = (reply?.byte() ?? 0) & 1 != 0
            view.rustPage?.drawAgain()
        }
        refresh()
        if handled, code == 124, !reply.people.contains(where: \.chosen) {
            input.setSelectedRange(NSRange(location: (input.string as NSString).length, length: 0))
        }
        return handled
    }

    public func textView(_ textView: NSTextView, shouldChangeTextIn affectedCharRange: NSRange, replacementString: String?) -> Bool {
        replacementString.flatMap(LoomSingleLine.joined)?.isEmpty != true
    }

    public func textDidChange(_ notification: Notification) {
        LoomSingleLineEditor.normalize(input)
        selectionAnchor = nil
        alignQuery()
        revealCaret()
        write()
    }

    public func textViewDidChangeSelection(_ notification: Notification) {
        selectionAnchor = nil
        if input.hasMarkedText() { write() }
        let previous = notification.userInfo?["NSOldSelectedCharacterRange"] as? NSRange
        caret.moved(from: previous, to: input.selectedRange())
        if input.string == reply.text { revealCaret() }
    }

    public func textView(_ textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        guard reply.enabled else { return false }
        if onCommand?(commandSelector) == true { return true }
        if #available(macOS 27.0, *), isSearch, moveVisually(commandSelector) { return true }
        let code: Int
        switch commandSelector {
        case #selector(NSResponder.insertNewline(_:)): code = 36
        case #selector(NSResponder.cancelOperation(_:)) where isSearch: code = 53
        case _ where isSearch: return false
        case #selector(NSResponder.moveLeft(_:)): code = 123
        case #selector(NSResponder.moveRight(_:)): code = 124
        case #selector(NSResponder.deleteBackward(_:)): code = 51
        default: return false
        }
        return !input.hasMarkedText() && step(code)
    }

    private func moveVisually(_ command: Selector) -> Bool {
        guard let step = LoomSearchFieldCaretMove.step(of: NSStringFromSelector(command)), !input.hasMarkedText(), input.selectedRanges.count == 1,
              let text = input.textStorage, let line = TextKitCaretLine(text, NSRange(location: 0, length: text.length)) else { return false }
        let move = LoomSearchFieldCaretMove(from: input.selectedRange(), anchor: selectionAnchor, forward: step.right != line.isRightToLeft, extending: step.extending) {
            line.neighbor(of: $0, right: step.right)
        }
        input.setSelectedRange(move.selection)
        selectionAnchor = move.anchor
        return true
    }

    private func place() {
        let target = reply.editor.offsetBy(dx: frame.minX, dy: frame.minY)
        if input.frame != target {
            input.frame = target
            revealCaret()
        }
        guard reply.visible != reply.editor else {
            if inputClip != nil {
                input.layer?.mask = nil
                inputClip = nil
            }
            return
        }
        input.wantsLayer = true
        let clip = inputClip ?? CALayer()
        LoomLayerTransaction.still {
            clip.backgroundColor = CGColor(gray: 0, alpha: 1)
            clip.frame = reply.visible.isEmpty ? .zero : reply.visible.offsetBy(dx: -reply.editor.minX, dy: -reply.editor.minY)
        }
        if inputClip == nil {
            inputClip = clip
            input.layer?.mask = clip
        }
    }

    private func revealCaret() {
        guard let manager = input.layoutManager, let container = input.textContainer, let text = input.textStorage else { return }
        let width = input.frame.width, padding = container.lineFragmentPadding
        let length = LoomTokenCaret.lineWidth(text: text.size().width, visible: width, padding: padding)
        if container.size.width != length { container.size.width = length }
        let character = caret.character(in: input.selectedRange(), focused: holdsResponder, length: text.length)
        let glyphs = manager.glyphRange(forCharacterRange: character, actualCharacterRange: nil)
        let offset = LoomTokenCaret.offset(showing: manager.boundingRect(forGlyphRange: glyphs, in: container), padding: padding,
                                           from: -input.textContainerInset.width, visible: width, line: length)
        if input.textContainerInset.width != -offset { input.textContainerInset.width = -offset }
    }

    func person(_ place: LoomTokenAccessibility) -> LoomTokenPerson? {
        reply.people.first { $0.id == place.id && $0.occurrence == place.occurrence }
    }

    func shownFrame(of person: LoomTokenPerson) -> CGRect {
        let shown = person.frame.offsetBy(dx: frame.minX, dy: frame.minY).intersection(frame)
        return shown.isNull || shown.isEmpty ? .zero : shown
    }

    func accessibilityChildren() -> [Any] {
        if input.isHidden { return [] }
        let parent = input.superview ?? view
        spoken = reply.people.map { person in
            let element = spoken.first { $0.id == person.id && $0.occurrence == person.occurrence } ?? LoomTokenAccessibility(self, person)
            element.setAccessibilityParent(parent)
            return element
        }
        return spoken + [input]
    }

    func press(_ person: LoomTokenPerson) -> Bool {
        let shown = shownFrame(of: person)
        guard reply.enabled, !shown.isEmpty, let view, let host = input.superview else { return false }
        let point = view.convert(CGPoint(x: shown.midX, y: shown.midY), from: host), window = view.convert(point, to: nil)
        guard view.rustPage?.pointer(0, at: point, window: window, flags: 0, extra: [.int(1)]) != nil else { return false }
        _ = view.rustPage?.pointer(1, at: point, window: window, flags: 0, extra: [.null, .bool(false)])
        refresh()
        return true
    }
}

public extension LoomLineFieldControl {
    enum State { case none, focus }

    var state: State { reply.open ? .focus : .none }
    var query: String { input.string }
    var textInput: NSTextView { input }
    var host: NSView? { input.superview }
    var bounds: CGRect { CGRect(origin: .zero, size: frame.size) }
    var layer: CALayer { element.flatMap { view?.rustPage?.place(of: $0) } ?? CALayer() }

    func change(state: State, animated: Bool) { state == .focus ? join() : cancel(animated) }
    func cancelSearch() { query.isEmpty ? cancel(true) : setString("") }

    func setString(_ string: String) {
        input.string = string
        textDidChange(Notification(name: NSText.didChangeNotification, object: input))
    }

    func cancel(_ animated: Bool) {
        setString("")
        leave()
    }
}

final class LoomTokenAccessibility: NSAccessibilityElement {
    private(set) weak var field: LoomLineFieldControl?
    let id: Int64
    let occurrence: Int

    init(_ field: LoomLineFieldControl, _ person: LoomTokenPerson) {
        self.field = field
        (id, occurrence) = (person.id, person.occurrence)
        super.init()
        setAccessibilityRole(.button)
    }

    override func accessibilityLabel() -> String? { field?.person(self)?.title }
    override func isAccessibilitySelected() -> Bool { field?.person(self)?.chosen == true }
    override func accessibilityPerformPress() -> Bool { field.flatMap { field in field.person(self).map(field.press) } ?? false }

    override func accessibilityFrame() -> NSRect {
        guard let field, let host = field.input.superview, let person = field.person(self) else { return .zero }
        let shown = field.shownFrame(of: person)
        return shown.isEmpty ? .zero : NSAccessibility.screenRect(fromView: host, rect: shown)
    }
}
