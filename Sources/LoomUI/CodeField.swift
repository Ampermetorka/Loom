import Foundation
import LoomCore

extension LoomView {
    public var focusesCodeField: Bool { focusedKeyField is CodeFieldLayer }

    func codeField(at p: CGPoint) -> (CodeFieldLayer, Int)? {
        guard renderer.codeFieldsCount > 0, let e = uncoveredControl(.codeField, at: p), let layer = e.renderObject as? CodeFieldLayer else { return nil }
        guard let index = layer.cell(at: layer.convert(p, from: content)) else { return nil }
        return (layer, index)
    }

    func codeFieldMouseDown(_ p: CGPoint) -> Bool {
        guard let (layer, index) = codeField(at: p) else { return false }
        layer.view = self
        layer.focus(index)
        return true
    }
}

final class CodeFieldLayer: LoomPageKeyField {
    let responder = LoomCodeFieldResponder()
    private weak var secret: LoomSecretField?
    private var spokenCells: [LoomCodeCellElement] = []
    private var spokenFocus: Int?
    private(set) lazy var accessibilityGroup = LoomCodeFieldAccessibility(self)

    override init() {
        super.init()
        responder.field = self
    }

    override init(layer: Any) { super.init(layer: layer) }

    required init?(coder: NSCoder) { fatalError() }

    override var keyResponder: LoomKeyFieldResponder { responder }
    var acceptsFocus: Bool { true }
    var locked: Bool { owner?.style.disabled == true }
    var digits: [Int?] { state.digits }
    var focusedCell: Int? { state.focused }
    var code: String { digits.compactMap { $0 }.map(String.init).joined() }
    private var state: (digits: [Int?], focused: Int?) { owner.flatMap { view?.rustPage?.code(of: $0) } ?? ([], nil) }
    var places: LoomCodeCells { LoomCodeCells(count: max(1, owner?.style.columns ?? 1), in: bounds.size) }

    override func reset() {
        super.reset()
        secret?.detach(self)
        (secret, spokenCells, spokenFocus) = (nil, [], nil)
        if let owner, let page = view?.rustPage, let id = page.identity(of: owner) { _ = page.observe([.string("forgetCode"), id]) }
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        guard !e.style.secretField.isEmpty, let field = view?.secretField(e.style.secretField), field !== secret || !field.isAttached(self) else { return }
        secret = field
        field.attach(self)
    }

    func cellFrame(_ i: Int) -> CGRect { places.frame(i) }

    func cell(at point: CGPoint) -> Int? { places.index(at: point) }

    func focus(_ index: Int) {
        guard 0..<places.count ~= index, responder.acceptsFirstResponder, isFocused || view?.window?.makeFirstResponder(responder) == true else { return }
        if focusedCell != index { type([.int(18), .int(index), .int(index + 1)]) }
    }

    override func tookFocus() {
        spokenFocus = focusedCell
        view?.rustPage?.drawAgain()
    }

    override func resignedFocus() {
        super.resignedFocus()
        spokenFocus = nil
        view?.rustPage?.drawAgain()
    }

    override func answered(_ reply: LoomRustReader) {
        var reply = reply
        guard let flags = reply.byte() else { return }
        view?.rustPage?.drawAgain()
        let last = spokenFocus
        spokenFocus = focusedCell
        if let cell = spokenFocus, cell != last { accessibilityCells[cell].announceFocus() }
        if flags & 64 != 0 { LoomModalMorph.beep() }
        guard flags & 32 != 0, let reports = reply.count() else { return }
        for _ in 0..<reports {
            guard reply.count() != nil, let kind = reply.byte(), let value = reply.value() else { return }
            if kind == 1, let code = value.asString { submit(code) }
        }
    }

    private func submit(_ code: String) {
        if let view, let e = owner { view.keyFieldSubmitted(e, code) }
    }

    func press(_ key: LoomCodeFieldKey, code: UInt16, shift: Bool) {
        switch key {
        case let .digit(digit): type([.int(12), .string(String(digit))])
        case .refuse: type([.int(11), .string(""), .null, .int(0)])
        default: type([.int(11), .int(Int(code)), .null, .int(shift ? 1 << 17 : 0)])
        }
    }

    func invoke() {
        guard !locked else { return }
        if digits.contains(nil) { focusAndShakeEmpty() } else { submit(code) }
    }

    func focusAndShakeEmpty() {
        guard digits.contains(nil), let owner, let page = view?.rustPage, let id = page.identity(of: owner) else { return }
        let shake: [Value] = [.int(16), id, .int(2)]
        if isFocused || responder.acceptsFirstResponder && view?.window?.makeFirstResponder(responder) == true { return type(shake) }
        page.type(shake)
        page.type([.int(16), .int(-1)])
        page.drawAgain()
    }

    func setSecretText(_ text: String) {
        guard let name = owner?.style.secretField, let page = view?.rustPage else { return }
        if page.observe([.string("secretField"), .string(name), .string(text)])?.firstFlag == true { page.drawAgain() }
    }

    func insert(_ values: [Int]) {
        guard values.count == places.count, !locked else { return }
        if !isFocused { focus(0) }
        type([.int(13), .string(values.map(String.init).joined())])
    }

    var accessibilityCells: [LoomCodeCellElement] {
        if spokenCells.count != places.count { spokenCells = (0..<places.count).map { LoomCodeCellElement(self, index: $0) } }
        return spokenCells
    }
}
