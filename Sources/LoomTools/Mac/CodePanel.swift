import AppKit
import LoomCompiler
import LoomCore
import LoomUI

final class CodePanel {
    private let window = NSPanel(contentRect: CGRect(x: 0, y: 0, width: 811, height: 340), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
    private let page: LoomView
    private weak var parent: NSWindow?
    private(set) var items: [LoomCompletionItem] = []
    private(set) var range = NSRange(location: 0, length: 0)
    private(set) var selected: LoomCompletionItem?
    var onAccept: ((LoomCompletionItem) -> Void)?
    var isVisible: Bool { window.isVisible }

    init() {
        let context = LoomUIContext(theme: CodeEditorInk(isDark: false).theme(), localize: { $0 })
        page = LoomView(document: CodeEditorDocument.panel, context: context, frame: window.frame, trust: .app, rendersInitially: false)
        page.backgroundToken = "clear"
        window.contentView = page
        window.isFloatingPanel = true
        window.hasShadow = true
        window.backgroundColor = .clear
        window.isOpaque = false
        page.onEmit = { [weak self] name, values in self?.receive(name, values) }
    }

    func show(items: [LoomCompletionItem], range: NSRange, partial: String, anchor: CGRect, parent: NSWindow) {
        (self.items, self.range) = (items, range)
        show("list", [.list(items.map(\.record)), .string(partial)], anchor, parent)
    }

    func show(_ doc: LoomDocEntry, preview: [String: Value] = [:], anchor: CGRect, parent: NSWindow) {
        var extras = preview
        extras["hint"] = "⌘-click or ⌥-click to jump to the declaration"
        if case let .prelude(_, _, text)? = doc.sourceLocation { extras["snippet"] = .string(text) }
        show("document", [doc.record, .record(LoomRecord(extras))], anchor, parent)
    }

    func show(_ help: LoomSignatureHelp, anchor: CGRect, parent: NSWindow) {
        show("sign", [help.record, .double(help.width)], anchor, parent)
    }

    private func show(_ name: String, _ values: [Value], _ anchor: CGRect, _ parent: NSWindow) {
        self.parent = parent
        let isDark = parent.effectiveAppearance.loomIsDark
        page.theme = CodeEditorInk(isDark: isDark).theme()
        page.handle("place", [.bool(isDark), Self.sides(anchor), parent.screen.map { Self.sides($0.visibleFrame) } ?? .null, Self.sides(parent.frame)])
        page.handle(name, values)
        page.updateNow()
    }

    func move(_ rows: Int) { page.handle("step", [.int(rows)]) }

    func hide() {
        guard parent != nil else { return }
        parent = nil
        window.parent?.removeChildWindow(window)
        window.orderOut(nil)
    }

    func contains(_ point: CGPoint) -> Bool { isVisible && window.frame.insetBy(dx: -8, dy: -8).contains(point) }

    private static func sides(_ rect: CGRect) -> Value { .list([rect.minX, rect.minY, rect.width, rect.height].map { .double(Double($0)) }) }

    private func receive(_ name: String, _ values: [Value]) {
        let index = values.first?.asInt ?? -1
        switch name {
        case "selected": selected = items.indices.contains(index) ? items[index] : nil
        case "picked" where items.indices.contains(index): onAccept?(items[index])
        case "scroll": page.scroll(id: values.first?.asString ?? "", toOffset: values.last?.asDouble ?? 0, animated: false)
        case "place":
            let sides = values.compactMap(\.asDouble)
            guard let parent, sides.count == 4 else { return }
            window.hidesOnDeactivate = parent.canBecomeKey
            window.setFrame(CGRect(x: sides[0], y: sides[1], width: sides[2], height: sides[3]), display: false)
            if window.parent == nil { parent.addChildWindow(window, ordered: .above) }
            window.orderFront(nil)
        default: break
        }
    }
}
