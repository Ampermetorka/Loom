import Foundation
import LoomCore

final class CodeDigits {
    struct Digit {
        let text: Character
        let pose: LoomCodeDigitMotion.Pose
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
            leaving.removeAll { !CodeDigits.isMoving(since: $0.start, at: time) }
            guard text != next else { return }
            if let text { leaving.append(Leaving(text: text, opacity: pose(at: time).opacity, start: time)) }
            (text, start) = (next, time)
        }
    }

    private var link: ElementLink
    private var cells: [Cell] = []

    init(_ e: Element) { link = e.link }

    private static func isMoving(since start: Double, at time: Double) -> Bool { time - start < LoomCodeDigitMotion.ease.duration }

    func show(_ digits: [Character], in e: Element, count: Int, at time: Double) {
        if link !== e.link { (link, cells) = (e.link, []) }
        let isNew = cells.isEmpty
        cells = Array(cells.prefix(count)) + Array(repeating: Cell(), count: max(0, count - cells.count))
        for i in cells.indices {
            let next = digits.indices.contains(i) ? digits[i] : nil
            if isNew { cells[i].text = next } else { cells[i].show(next, at: time) }
        }
    }

    func digits(in cell: Int, at time: Double) -> [Digit] {
        let cell = cells[cell], leaving = cell.leaving.map { Digit(text: $0.text, pose: $0.pose(at: time)) }
        return leaving + (cell.text.map { [Digit(text: $0, pose: cell.pose(at: time))] } ?? [])
    }

    func isMoving(at time: Double) -> Bool {
        cells.contains { !$0.leaving.isEmpty || $0.text != nil && Self.isMoving(since: $0.start, at: time) }
    }
}

extension Painter {
    func code(_ e: Element, _ canvas: Canvas) {
        let active = field?.element === e ? field : nil, cells = FieldLayout(e, type, field: active, texts: texts).cells
        let digits = look(e).digits ?? CodeDigits(e)
        digits.show(Array(active?.edit.text ?? texts.text(e)), in: e, count: cells.count, at: time)
        if digits.isMoving(at: time) { again(1.0 / 60) }
        let face = Face(family: Palette.monospaced, size: 24, weight: Palette.weight("medium"))
        let ink = palette.ink(.token(e.style.disabled ? "secondary" : "text"), "text")
        for (index, cell) in cells.enumerated() {
            let c = shaken(e, cell: index, canvas)
            let current = !e.style.disabled && index == active.map { min($0.edit.caret, Field.limit(e) - 1) }
            c.fill(cell, Radii(10), palette.ink(.token("surface"), "surface"), border: current ? 1 : 0, borderInk: palette.ink(.token("accent"), "accent"))
            for digit in digits.digits(in: index, at: time) where digit.pose.opacity > 0 {
                let block = type.line(String(digit.text), face, ink), pose = digit.pose
                var c = c
                c.alpha *= pose.opacity
                c.t = Affine.translation(Double(-cell.midX), Double(-cell.midY)).then(.scale(pose.scale, pose.scale))
                    .then(.translation(Double(cell.midX), Double(cell.midY) + pose.rise)).then(c.t)
                c.text(block, x: Double(cell.minX), y: Double(cell.midY - block.size.height / 2), width: Double(cell.width), align: .center)
            }
        }
    }
}
