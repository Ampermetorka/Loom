import LoomBridge
import LoomCore
import LoomCoreAnimationCA

extension LoomView {
    func pageToFind() -> LoomBridgeObject? {
        guard let rustPage, rustPage.isLive else { return nil }
        rustPage.flushPendingSync()
        return runtime.pageSession?.handle
    }
    func searchMeasurer(_ projection: LoomTextFindProjection) -> TextMeasurer? { textSystem }
    func invalidateRenderedText() { accessibilityGroupContext = nil; dropRenderedText() }

    private func ink(_ leaf: inout LoomRustReader, size: CGSize, revealed: Bool) -> Value? {
        var style = Style()
        return leaf.readLeaf(into: &style).map { textSystem.foundInk(style, font: $0.font, foreground: $0.foreground, size: size, revealed: revealed) }
    }

    func readShownTexts(_ state: LoomRenderedTextState, _ page: LoomBridgeObject) -> [Value]? {
        guard var reply = page.observe([.string("findTexts"), .list(interactionHidden.map { .string($0) }), .bool(false)]) else { return nil }
        var texts: [Value] = []
        while !reply.isAtEnd {
            guard let node = reply.integer(4), let ordinal = reply.integer(4), let open = reply.byte(), let size = reply.size(), let length = reply.count(), var leaf = reply.slice(length) else { return nil }
            let layer = rustPage?.letters(Int(node), Int(ordinal))
            guard let text = ink(&leaf, size: layer?.bounds.size ?? size, revealed: open != 0) else { return nil }
            texts.append(text)
        }
        return texts
    }
}
