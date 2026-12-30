import LoomCore

enum EditorTreeModel {
    static func flags(_ element: Element) -> String {
        var flags: [String] = []
        if element.style.hidden { flags.append("hidden") } else if !element.rendered { flags.append("culled") }
        if element.isLazy { flags.append("lazy \(element.rowCount)") }
        return flags.joined(separator: " ")
    }

    static func rows<Row>(root: Element, limit: Int, makeRow: (Element, Int, Int) -> Row) -> [Row] {
        var rows: [Row] = []
        func visit(_ element: Element, depth: Int) {
            guard rows.count < limit else { return }
            rows.append(makeRow(element, rows.count, depth))
            for child in element.children { visit(child, depth: depth + 1) }
        }
        visit(root, depth: 0)
        return rows
    }
}
