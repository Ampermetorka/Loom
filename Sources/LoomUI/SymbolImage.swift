import Foundation
import LoomCore

extension LoomSymbolStyle {
    private static let naturalSizes = LoomSymbolSizes()

    static func naturalSize(_ s: borrowing Style, font: FontSpec) -> CGSize? {
        guard #available(macOS 11.0, *), let style = of(s.leafImage.symbol, name: s.image), style.size > 0, isAvailable(s.image) else { return nil }
        let name = s.image, weight = style.weight ?? font.weight ?? "regular"
        return naturalSizes.size(name: name, size: style.size, weight: weight) {
            LoomImage(symbol: name, size: style.size, weight: LoomTheme.weight(weight))?.size
        }
    }

    static func of(_ symbol: Value, name: String) -> LoomSymbolStyle? { style(from: symbol, isSymbol: ImageLayer.isSymbolName(name)) }
    static func fallback(_ symbol: Value, name: String) -> String? { fallback(from: symbol, isSymbol: ImageLayer.isSymbolName(name), available: { isAvailable(name) }) }
    static func fallback(_ e: Element, name: String) -> String? { fallback(e.style.symbol, name: name) }

    static func rasterSize(_ s: borrowing Style, font: FontSpec, mode: String, scale: CGFloat) -> CGSize? {
        guard !mode.isEmpty, LoomImageTransform.nine(mode) == nil, LoomImageTransform.slice(mode) == nil, scale > 0, let natural = naturalSize(s, font: font) else { return nil }
        return rasterSize(natural: natural, mode: mode, hasSliceOrNine: false, scale: scale)
    }
}
