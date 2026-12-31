import LoomCore

extension Screen {
    public func moveRow(of e: Element, by offset: Int) {
        guard let (loop, row) = e.reorderableRow, let from = loop.reorderIndex(of: row) else { return }
        guard let to = loop.rowDestination(from: from, by: offset) else { return }
        let neighbor: Element?
        if loop.isLazy {
            neighbor = runtime.realize(loop, row: to)
        } else {
            guard loop.children.indices.contains(to) else { return }
            neighbor = loop.children[to]
        }
        guard let neighbor, neighbor.isMovableRow,
              row.parent === loop, row.isMovableRow, loop.reorderIndex(of: row) == from,
              loop.reorderIndex(of: neighbor) == to, runtime.moveRow(loop, from: from, to: to) else { return }
        runtime.performMove(loop, from: from, to: to)
    }
}
