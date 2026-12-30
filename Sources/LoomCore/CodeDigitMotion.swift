import Foundation
import LoomGeometry

public struct LoomCodeDigitMotion {
    public struct Pose: Equatable {
        public let rise: Double
        public let scale: Double
        public let opacity: Double
    }

    public static let ease = LoomCurve(kind: .timing("easeOut"), duration: 0.2, delay: 0)
    private static let top: CGFloat = 7, rise: CGFloat = 5, smallest: CGFloat = 0.1, least: CGFloat = 0.01
    private static let growth = LoomSpringCurve(mass: 5, stiffness: 900, damping: 88, settlingIn: ease.duration)

    public let frame: CGRect

    public init(size: CGSize) {
        frame = CGRect(x: ((LoomCodeCells.side - size.width) / 2).rounded(), y: Self.top, width: size.width, height: size.height)
    }

    public static func entering(at elapsed: Double) -> Pose {
        guard elapsed < ease.duration else { return Pose(rise: 0, scale: 1, opacity: 1) }
        let shown = ease.progress(at: elapsed), left = growth.remaining(at: max(0, elapsed))
        return Pose(rise: Double(rise) * (1 - shown), scale: 1 - Double(1 - smallest) * left, opacity: shown)
    }

    public static func leaving(at elapsed: Double, from opacity: Double = 1) -> Pose {
        let gone = ease.progress(at: elapsed)
        return Pose(rise: 0, scale: 1 - Double(1 - least) * gone, opacity: opacity * (1 - gone))
    }
}

public struct LoomCodeDigitCells {
    public struct Digit: Equatable {
        public let text: Character
        public let pose: LoomCodeDigitMotion.Pose
    }

    private struct Leaving {
        let text: Character
        let opacity: Double
        let start: Double

        func pose(at time: Double) -> LoomCodeDigitMotion.Pose { LoomCodeDigitMotion.leaving(at: time - start, from: opacity) }
    }

    private struct Cell {
        var text: Character?
        var start = -Double.infinity
        var leaving: [Leaving] = []

        func pose(at time: Double) -> LoomCodeDigitMotion.Pose { LoomCodeDigitMotion.entering(at: time - start) }

        mutating func show(_ next: Character?, at time: Double) {
            leaving.removeAll { !LoomCodeDigitCells.isMoving(since: $0.start, at: time) }
            guard text != next else { return }
            if let text { leaving.append(Leaving(text: text, opacity: pose(at: time).opacity, start: time)) }
            (text, start) = (next, time)
        }
    }

    private var cells: [Cell] = []

    public init() {}

    public mutating func reset() { cells = [] }

    private static func isMoving(since start: Double, at time: Double) -> Bool { time - start < LoomCodeDigitMotion.ease.duration }

    public mutating func show(_ entry: LoomCodeEntry, at time: Double) {
        let isNew = cells.isEmpty, count = entry.digits.count
        cells = Array(cells.prefix(count)) + Array(repeating: Cell(), count: max(0, count - cells.count))
        for i in cells.indices {
            let next = entry.text(at: i).first
            if isNew { cells[i].text = next } else { cells[i].show(next, at: time) }
        }
    }

    public func digits(in cell: Int, at time: Double) -> [Digit] {
        guard cells.indices.contains(cell) else { return [] }
        let current = cells[cell], leaving = current.leaving.map { Digit(text: $0.text, pose: $0.pose(at: time)) }
        return leaving + (current.text.map { [Digit(text: $0, pose: current.pose(at: time))] } ?? [])
    }

    public func isMoving(at time: Double) -> Bool {
        cells.contains { !$0.leaving.isEmpty || $0.text != nil && Self.isMoving(since: $0.start, at: time) }
    }
}
