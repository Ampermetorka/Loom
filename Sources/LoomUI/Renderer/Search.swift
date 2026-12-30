import CLoomBridge
import CLoomHost
import Foundation
import LoomCore
import LoomCoreAnimation

public struct SearchLayout {
    static let textPadding: CGFloat = 5
    static let promptPadding: CGFloat = 2

    let model: LoomSearchFieldModel
    private let frames: LoomSearchFieldLayout
    private let promptSize: CGSize
    private let mirrored: Bool

    init(_ e: Element, block: TextBlock, images: Images, focused: Bool, hasText: Bool) {
        let s = e.style, padding = s.logicalPadding
        promptSize = CGSize(width: block.size.width.rounded(.up), height: block.size.height.rounded(.up))
        mirrored = e.rightToLeft
        model = LoomSearchFieldModel(state: focused ? .focus : .none, hasText: hasText, isLoading: s.loading, isBare: s.stripWheel)
        frames = LoomSearchFieldLayout(size: e.frame.size, placeholderSize: CGSize(width: promptSize.width + Self.promptPadding * 2, height: promptSize.height),
                                       searchImageSize: images.size("icon.searchField", or: .magnifier), clearSize: images.size("icon.searchClear", or: .clear), alignsLeft: model.showsText,
                                       bareInsets: s.stripWheel ? .init(left: padding.leading, right: padding.trailing) : nil)
    }

    var area: CGRect {
        let input = frames.inputFrame
        return placed(CGRect(x: input.minX + Self.textPadding, y: 0, width: max(0, input.width - Self.textPadding * 2), height: frames.size.height))
    }

    var icon: CGRect? {
        guard !model.isBare else { return nil }
        return placed(frames.iconFrame.offsetBy(dx: frames.holderFrame.minX, dy: frames.holderFrame.minY))
    }

    var prompt: CGRect? {
        guard !model.isBare, !model.hasText else { return nil }
        return placed(CGRect(x: frames.holderFrame.minX + frames.placeholderFrame.minX + Self.promptPadding, y: 0, width: promptSize.width, height: frames.size.height))
    }

    var spinner: CGRect? { model.showsSpinner ? placed(frames.spinnerFrame) : nil }

    func clear(scale: CGFloat) -> CGRect? { model.showsClear && !model.isBare ? placed(frames.clearFrame(scale: scale)) : nil }

    func cancels(at point: CGPoint, scale: CGFloat) -> Bool {
        let p = mirrored ? CGPoint(x: frames.size.width - point.x, y: point.y) : point
        return model.release(at: p, pressedClear: model.showsClear, isResponder: true, in: frames, scale: scale) == .cancel
    }

    private func placed(_ rect: CGRect) -> CGRect {
        mirrored ? CGRect(x: frames.size.width - rect.maxX, y: rect.minY, width: rect.width, height: rect.height) : rect
    }
}

final class SearchSlide {
    private var slide = LoomSearchSlide()
    var pause = LoomPausedLoop()

    static func of(_ e: Element) -> SearchSlide { e.drawn(by: SearchSlide()) }

    func offset(to x: Double, focused: Bool, still: Bool, at time: Double) -> Double {
        slide = loom_search_slide(slide, x, focused, still, time)
        return slide.offset
    }
}

enum SearchIcon {
    case image(String, Ink?)
    case glyph(LoomSearchFieldIcon, Ink)

    func tinted(_ color: Ink) -> SearchIcon {
        switch self {
        case let .image(name, _): return .image(name, color)
        case let .glyph(icon, _): return .glyph(icon, color)
        }
    }
}

extension Images {
    func size(_ name: String, or glyph: LoomSearchFieldIcon) -> CGSize { (holds(name) ? size(name) : nil) ?? glyph.size }
}
