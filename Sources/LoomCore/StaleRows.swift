import LoomGeometry

extension Element {
    package func row(before y: CGFloat) -> Int { gridRowStart(max(0, rowOffsets.prefixEnd { $0 < y } - 1)) }
}

extension LoomRustSession {
    @discardableResult
    package func realizeRevealedRows() -> Bool {
        var changed = false
        for rows in lazyForEaches where rows.layoutParentKind == .hlist && !rows.isConcealed {
            var node = rows.layoutParent?.layoutParent
            while let current = node, current.kind != .hscroll { node = current.layoutParent }
            if let id = node?.unrealisedRevealId, realizeRow(withId: id, in: rows) != nil { changed = true }
        }
        return changed
    }
}

extension Element {
    public var unrealisedRevealId: String? {
        guard kind == .hscroll else { return nil }
        let id = style.text
        guard !id.isEmpty, revealed.id != id, layoutDescendant(id: id) == nil else { return nil }
        return id
    }

    func layoutDescendant(id: String) -> Element? {
        for c in layoutChildren {
            if c.storedStyle.id == id { return c }
            if let d = c.layoutDescendant(id: id) { return d }
        }
        return nil
    }
}
