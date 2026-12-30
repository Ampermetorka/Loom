import Foundation
import LoomCore

extension Screen {
    func rowMoves(_ e: Element) -> [ReorderMove.Action] {
        guard !rustHoldsRow, let (loop, row) = e.reorderableRow, let index = loop.reorderIndex(of: row), let range = loop.movableRange(around: index, reach: 1) else { return [] }
        return ReorderMove.actions(from: index, in: range, horizontal: row.layoutChildren.first?.layoutParent?.rowLineIsHorizontal == true) { runtime.environment?.localized($0) }
    }

    public func moveRow(of e: Element, by offset: Int) {
        guard let (loop, row) = e.reorderableRow, let from = loop.reorderIndex(of: row) else { return }
        runtime.realize(loop, row: from + offset)
        guard let range = loop.movableRange(around: from, reach: 1), let to = ReorderMove.destination(from: from, by: offset, in: range), runtime.moveRow(loop, from: from, to: to) else { return }
        runtime.performMove(loop, from: from, to: to)
    }
}
