import CLoomBridge
import Foundation
import LoomBridge

package struct LoomRustSwipe {
    package enum Kind: Int { case row, drag, view }

    package struct Held {
        package let kind: Kind

        init?(_ value: Value) {
            guard case let .list(items) = value, items.count == 5, case let .int(code) = items[0], let kind = Kind(rawValue: code), case .int = items[1],
                  case .int = items[2], case .double = items[3], case let .list(samples) = items[4], samples.count.isMultiple(of: 2), samples.allSatisfy({ $0.asDouble != nil }) else { return nil }
            self.kind = kind
        }
    }

    package struct Call {
        private static let reportShape = LoomShape.of(sorted: ["phase", "progress", "translation", "velocity"])
        package let id: Int, node: Int32, argument: Value

        package init?(_ value: Value) {
            guard case let .list(items) = value, items.count == 3, case let .int(id) = items[0], case let .int(node) = items[1] else { return nil }
            (self.id, self.node) = (id, Int32(truncatingIfNeeded: node))
            if case let .list(report) = items[2] { argument = .record(LoomRecord(shape: Self.reportShape, values: report)) } else { argument = items[2] }
        }
    }

    package var id: Int
    package let node: Int32, isOpen: Bool, rightToLeft: Bool, delivered: Bool, direction: CGFloat
    package private(set) var motion: LoomSwipeMotion, tracking: Bool, pressed: Int?, aimed: Bool, deadline: Double?, needsIcons: Bool
    package var icons: [Value] = []
    private var time: Double, awaitsUpdate: Bool
    private let samples: Value

    package mutating func close(at now: Double, animated: Bool) {
        if loom_swipe_step(motion.writing(), direction, time, now, animated) {
            (time, awaitsUpdate) = (now, false)
        }
        (tracking, pressed, aimed, deadline, needsIcons) = (false, nil, false, nil, false)
    }

    init?(_ value: Value) {
        guard case let .list(items) = value, items.count == 15, case let .int(id) = items[0], case let .int(node) = items[1], case let .double(direction) = items[4],
              case let .double(time) = items[5], case let .int(motion) = items[6], case let .int(pressed) = items[10], case let .list(samples) = items[13],
              samples.count.isMultiple(of: 2) else { return nil }
        let fields = samples.compactMap(\.asDouble)
        guard fields.count == samples.count, let object = try? LoomBridgeObject(LoomBridgeAnswer(id: UInt64(bitPattern: Int64(motion)), length: 0, state: LOOM_BRIDGE_DONE)) else { return nil }
        (self.id, self.node, isOpen, rightToLeft) = (id, Int32(truncatingIfNeeded: node), items[2].isTruthy, items[3].isTruthy)
        (self.direction, self.time, self.motion, awaitsUpdate) = (direction > 0 ? 1 : -1, time, LoomSwipeMotion(object), items[7].isTruthy)
        self.samples = .list(fields.map(Value.double))
        (delivered, tracking, self.pressed, aimed, deadline) = (items[8].isTruthy, items[9].isTruthy, pressed < 0 ? nil : pressed, items[11].isTruthy, items[12].asDouble)
        needsIcons = items[14].isTruthy
    }

    package static func read(_ values: [Value]) -> (rows: [LoomRustSwipe], held: Held?, calls: [Call])? {
        guard values.count == 3, case let .list(rows) = values[0], case let .list(calls) = values[2] else { return nil }
        return (rows.compactMap { LoomRustSwipe($0) }, Held(values[1]), calls.compactMap { Call($0) })
    }

    package var value: Value {
        .list([.int(id), .int(0), .bool(isOpen), .bool(rightToLeft), .double(Double(direction)), .double(time), .int(Int(bitPattern: UInt(motion.object?.id ?? 0))),
               .bool(awaitsUpdate), .bool(delivered), .bool(tracking), .int(pressed ?? -1), .bool(aimed), deadline.map { .double($0) } ?? .null,
               samples, .list(icons)])
    }
}
