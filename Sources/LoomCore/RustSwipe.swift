import Foundation
import LoomBridge

package struct LoomRustSwipe {
    package enum Held: Int { case row, drag, view }

    package struct Button {
        package let id: String, color: LoomColor, iconSide: CGFloat

        init?(_ value: Value) {
            guard case let .list(items) = value, items.count == 3, let rgba = items[1].asList?.compactMap(\.asDouble), rgba.count == 4,
                  let side = items[2].asDouble else { return nil }
            (id, iconSide) = (items[0].text, CGFloat(side))
            color = .loomSRGB(red: rgba[0], green: rgba[1], blue: rgba[2], alpha: rgba[3])
        }
    }

    package let instance: Int, name: String, isActive: Bool, isOpen: Bool, asks: [Button], plays: [Int]

    init?(_ value: Value) {
        guard case let .list(items) = value, items.count == 6, case let .int(instance) = items[0],
              let asks = items[4].asList, let plays = items[5].asList else { return nil }
        (self.instance, name, isActive, isOpen) = (instance, items[1].text, items[2].isTruthy, items[3].isTruthy)
        (self.asks, self.plays) = (asks.compactMap(Button.init), plays.compactMap(\.asInt))
    }

    package static func read(_ values: [Value]) -> (rows: [LoomRustSwipe], held: Held?)? {
        guard values.count == 2, case let .list(rows) = values[0] else { return nil }
        return (rows.compactMap(LoomRustSwipe.init), values[1].asInt.flatMap(Held.init))
    }
}
