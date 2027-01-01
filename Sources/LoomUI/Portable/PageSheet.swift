import Foundation
import LoomApp; import LoomCore
import LoomNavigation

final class PageSheet: ModalSheetContent {
    private weak var page: Page?
    private let view: LoomView, sheet: ModalSheet
    private var ready: (() -> Void)?
    private var frameShown = CGRect.zero

    init(_ page: Page, _ view: LoomView, over window: LoomPlatformWindow, covering parent: LoomPlatformView?) {
        (self.page, self.view) = (page, view)
        let region = LoomModalMorphContext.currentRegion
        let owner = region == nil && LoomModalMorphContext.current == nil ? LoomModalMorphContext.consumeOwner() : nil
        let source = region == nil ? LoomModalMorphContext.current ?? owner.map { view in { [weak view] in view } } : nil
        let bounds = (parent ?? window.contentView)?.bounds ?? view.bounds
        sheet = ModalSheet(over: window, covering: parent, "sheet", [view.value(of: "modal") ?? .null, .bool(view.value(of: "full")?.isTruthy == true),
            LoomDocumentModal.rectValue(bounds), .double(LoomDocumentModal.host.inset(window)), .bool(source != nil), .bool(region != nil)])
        (sheet.source, sheet.region) = (source, region.map { region in { region().map { .init(view: $0.view, rect: $0.rect) } } })
        let frame = ModalFrame(view, in: view)
        view.frame = sheet.opening.frame("rect")
        frame.outline = sheet.opening.dimension("corner")
        frame.resize(to: view.bounds.size)
        view.runtime.set("motionStyle", .record(LoomDocumentModal.metrics))
        if sheet.opening["preview"] == .bool(true) { view.allowsHitTest = { _ in false } }
        view.passesThroughNonInteractive = sheet.opening["pointer"] == .bool(true)
        view.onEmit = { [weak self] in _ = self?.sheet.route($0, $1) }
        view.onFrameSizeChange = { [weak self, weak frame] _, size in
            frame?.resize(to: size)
            self?.tell("resized", .double(size.width), .double(size.height))
        }
        sheet.attach(frame, self)
        page.onLeave = { [self] in
            let animated = fact("animated") != .bool(false)
            sheet.dismiss(common: animated, delay: animated ? nil : 0)
        }
        sheet.bind()
    }

    deinit { view.removeFromSuperview() }

    func show() {
        sheet.frame.open()
        sheet.show { [weak self] ready in
            self?.ready = ready
            return {}
        }
        DispatchQueue.main.async { [weak self] in self?.reach(.updated, [:]) }
    }

    private func fact(_ name: String) -> Value? { sheet.frame.field("modal", name) }
    private func tell(_ step: Value...) { page?.emit("modal", step) }

    var policy: [Value] { [view.value(of: "modal") ?? .null, view.value(of: "footer") ?? .null] }
    var motion: ModalSheet.Motion {
        let facts = sheet.opening
        return (facts.layoutName("motion"), facts["from"] ?? .null, sheet.frame.value("full")?.isTruthy == true, sheet.frame.value("blur")?.isTruthy == true,
                facts["animated"] == .bool(true), facts["focus"].flatMap { $0.isNull ? nil : $0 == .bool(true) })
    }
    var background: LoomColor? { view.visualStyle(ofElement: "modal.container")?.background.map { view.theme.color($0, default: "clear") } }
    var cornerRadius: CGFloat { view.visualStyle(ofElement: "modal.container")?.cornerRadius ?? LoomDocumentModal.metrics.dimension("morphCorner") }
    var responder: LoomFocusTarget? { Self.responder(in: sheet.frame.box) }

    private static func responder(in view: LoomPlatformView) -> LoomFocusTarget? {
        for child in view.subviews {
            if let page = child as? any LoomPageView { return page.firstTextInputResponder() as? LoomFocusTarget ?? page as? LoomFocusTarget }
            if let found = responder(in: child) { return found }
        }
        return nil
    }

    func contains(_ host: LoomFocusHost) -> Bool { false }

    func bind(_ keys: LoomDocumentModal.Bindings?) {
        sheet.monitor?.cancel()
        if let keys { sheet.listen(keys) }
    }

    func perform(_ action: String, _ arguments: [Value]) -> KeyHandlerResult? {
        guard action == "askEscape" || action == "askReturn" else {
            page?.emit(action, arguments)
            return nil
        }
        var taken = false
        page?.call("modal." + action, arguments, .action) { taken = (try? $0.get()) == .bool(true) }
        if !taken, action == "askEscape" { _ = sheet.route("rejected") }
        return taken ? .invoked : nil
    }

    func reach(_ step: ModalSheet.Step, _ plan: LoomRecord) {
        switch step {
        case .updated:
            if let morph = sheet.morph, morph.isOpening, sheet.frame.boxFrame != frameShown { morph.retarget(to: sheet.frame.boxFrame, contentSize: sheet.frame.clipFrame.size) }
            frameShown = sheet.frame.boxFrame
            guard let ready, fact("wait") != .bool(true) else { return }
            self.ready = nil
            ready()
        case .appeared: tell("appeared")
        case .gone:
            tell("closed")
            page?.onLeave = nil
            page?.close()
        default: break
        }
    }
}
