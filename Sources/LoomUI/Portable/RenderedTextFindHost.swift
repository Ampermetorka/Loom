import Foundation
import LoomApp; import LoomBridge
import LoomCore

final class LoomRenderedTextState {
    private(set) var generation = UUID()
    var rows: LoomLazyTextFindRows?
    var texts: (page: LoomBridgeObject, generation: Int)?, highlights = LoomFindHighlightStore(), isNotifying = false
    func invalidate() {
        (generation, texts) = (UUID(), nil)
        highlights.invalidate()
    }
}

extension LoomView {
    public func renderedTextSnapshot(maximumGlyphs: Int = 262_144) -> LoomRenderedTextSnapshot {
        precondition(Thread.isMainThread)
        let state = renderedTextState ?? LoomRenderedTextState(); renderedTextState = state
        state.invalidate(); state.highlights.clear()
        func empty(_ omissions: Set<LoomRenderedTextSnapshot.Omission>) -> LoomRenderedTextSnapshot { .init(generation: state.generation, segments: [], omissions: omissions) }
        guard !hasPendingUpdate, let page = pageToFind() else { return empty([.pendingUpdate]) }
        guard !isHiddenOrHasHiddenAncestor else { return empty([]) }
        guard let glyphs = readShownTexts(state, page), var reply = page.observe([.string("findGlyphs"), .null, .int(max(0, maximumGlyphs)), .list(glyphs)]),
              let generation = reply.count(), let omitted = reply.byte(), let count = reply.count() else { return empty([.pendingUpdate]) }
        let segments = (0..<count).compactMap { index -> LoomRenderedTextSegment? in
            guard let start = reply.count(), let text = reply.text() else { return nil }
            return .init(id: LoomRenderedTextID(generation: state.generation, index: index), text: text, sourceRange: NSRange(location: start, length: text.utf16.count))
        }
        let kinds: [(UInt8, LoomRenderedTextSnapshot.Omission)] = [(1, .unrealizedContent), (2, .unsupportedContent), (4, .limitExceeded)]
        state.texts = (page, generation)
        return LoomRenderedTextSnapshot(generation: state.generation, segments: segments, omissions: Set(kinds.filter { omitted & $0.0 != 0 }.map(\.1)), texts: state.texts)
    }
    public func isCurrent(_ snapshot: LoomRenderedTextSnapshot) -> Bool {
        precondition(Thread.isMainThread)
        return !hasPendingUpdate && renderedTextState?.generation == snapshot.generation
    }
    public func clearFindHighlights() { precondition(Thread.isMainThread); renderedTextState?.highlights.clear() }
    public func renderedRowsDidChange() { invalidateRenderedText() }
    public func spoilersDidChange() { textVisibilityGeneration &+= 1; invalidateRenderedText() }
    @discardableResult
    public func setFindHighlights(_ matches: [LoomRenderedTextMatch], selected: LoomRenderedTextMatch? = nil, color: LoomColor, selectedColor: LoomColor) -> Bool {
        precondition(Thread.isMainThread)
        renderedTextState?.highlights.clear()
        if matches.isEmpty, selected == nil { return true }
        guard let state = renderedTextState, let marks = foundMarks(matches, selected: selected) else { return false }
        return showFoundMarks(marks, in: state, color: color, selectedColor: selectedColor)
    }
    func foundMarks(_ matches: [LoomRenderedTextMatch], selected: LoomRenderedTextMatch? = nil) -> [(text: Int, normal: [CGRect], selected: [CGRect])]? {
        guard !hasPendingUpdate, !isHiddenOrHasHiddenAncestor, let state = renderedTextState, let texts = state.texts, (matches + [selected].compactMap { $0 }).allSatisfy({ $0.segmentID.generation == state.generation }),
              var reply = texts.page.observe([.string("findMarks"), .int(texts.generation), .list(matches.flatMap(\.place)), selected.map { .list($0.place) } ?? .null]),
              let count = reply.count() else { return nil }
        func rects() -> [CGRect] { (0..<(reply.count() ?? 0)).compactMap { _ in reply.rect() } }
        return (0..<count).compactMap { _ in reply.count().map { (text: $0, normal: rects(), selected: rects()) } }
    }
    func reveal(_ match: LoomRenderedTextMatch) -> Bool {
        guard !hasPendingUpdate, !isHiddenOrHasHiddenAncestor, let state = renderedTextState, let texts = state.texts, match.segmentID.generation == state.generation,
              var steps = texts.page.observe([.string("findReveal"), .int(texts.generation), .list(match.place), .double(findRevealScale)]), let text = steps.count() else { return false }
        return showFound(&steps, from: state.highlights.element(text))
    }
    func projectionTheme(images: ((String) -> LoomPixelImage?)?) -> LoomTheme {
        var projection = theme
        (projection.images, projection.prefetchImages, projection.wallpaperProvider, projection.hostTextContentFilter) = (images, nil, nil, nil); return projection
    }
    func dropRenderedText() {
        guard let state = renderedTextState else { return }; state.invalidate()
        guard onRenderedTextInvalidated != nil else { return state.highlights.clear() }
        guard !state.isNotifying else { return }
        state.isNotifying = true
        DispatchQueue.main.async { [weak self, weak state] in
            guard let self, let state, self.renderedTextState === state else { return }
            state.isNotifying = false; self.onRenderedTextInvalidated?()
            if state.highlights.hasOldHighlights { state.highlights.clear() }
        }
    }
}
