import CLoomHost
import Foundation
import LoomCore

struct SystemSymbol {
    struct Look: Hashable {
        let name: String
        let points: Double
        let weight: Double
        let scale: Double
        var fillsPixels = false
    }

    static let limit = 256
    let id: UInt32
    let size: CGSize

    init?(_ look: Look) {
        let made = loom_image_symbol(look.name, Float(look.points), Float(look.weight), Float(look.scale), look.fillsPixels)
        guard made.id != 0 else { return nil }
        (id, size) = (made.id, CGSize(width: Double(made.w), height: Double(made.h)))
    }
}

extension Images {
    func drawsSymbol(_ name: String) -> Bool { Self.isSymbol(name) && (holds(name) || systemSymbol(name, points: 16, weight: 400) != nil) }

    func systemSymbol(_ name: String, points: Double, weight: Double, scale: Double = 1, fillsPixels: Bool = false) -> SystemSymbol? {
        guard Self.isSymbol(name), name.utf8.count <= 128, !holds(name) else { return nil }
        return systemSymbol(SystemSymbol.Look(name: name, points: max(1, (points * 2).rounded() / 2), weight: weight, scale: scale, fillsPixels: fillsPixels))
    }

    func hasSystemSymbol(_ name: String) -> Bool {
        Self.isSymbol(name) && name.utf8.count <= 128 && systemSymbol(SystemSymbol.Look(name: name, points: 16, weight: 400, scale: 1)) != nil
    }

    private func systemSymbol(_ look: SystemSymbol.Look) -> SystemSymbol? {
        if let known = symbols[look] { return known }
        if symbols.count >= SystemSymbol.limit {
            symbols.values.forEach { if let symbol = $0 { loom_image_symbol_close(symbol.id) } }
            symbols.removeAll()
        }
        let made = SystemSymbol(look)
        symbols[look] = .some(made)
        return made
    }

    static func symbolWeight(_ e: Element) -> Double {
        Palette.weight(LoomSymbolStyle.style(from: e.style.symbol, isSymbol: true)?.weight ?? e.effectiveFont.weight ?? "regular")
    }

    func symbolSize(_ name: String, _ e: Element) -> CGSize? {
        guard let style = LoomSymbolStyle.style(from: e.style.symbol, isSymbol: Self.isSymbol(name)), style.size > 0 else { return nil }
        if let symbol = systemSymbol(name, points: Double(style.size), weight: Self.symbolWeight(e)) { return symbol.size }
        return size(name).flatMap(style.natural)
    }
}
