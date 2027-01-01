import LoomGeometry

extension Element {
    var passesRowModifiers: Bool { kind.isTransparent && kind != .forEach }
    public var hasPinnedHeaders: Bool { isLazy && lazyState.pinsHeaders }

    public var pinnedHeader: (row: Element, dy: CGFloat)? {
        guard let pin = headerPin, pin.dy > 0, let row = lazyRows?[pin.index] else { return nil }
        return (row, pin.dy)
    }

    public func stickyViews(in row: Element) -> [Element] {
        guard !stickyNodes.isEmpty else { return [row] }
        var views: [Element] = [], isMixed = false
        func visit(_ e: Element) {
            for child in e.children where !child.style.hidden {
                if child.passesRowModifiers {
                    visit(child)
                } else if stickyNodes.contains(child.node) {
                    views.append(child)
                } else {
                    isMixed = true
                }
            }
        }
        visit(row)
        return isMixed && !views.isEmpty ? views : [row]
    }

    public var pinnedViews: [Element] { pinnedRow.map { stickyViews(in: $0.row) } ?? [] }

    public func pinnedShift(of child: Element, usingHeader: Bool = false) -> CGFloat? {
        var loop = self, row = child
        while loop.kind != .forEach {
            guard loop.kind.isTransparent, let parent = loop.parent else { return nil }
            row = loop
            loop = parent
        }
        guard let pin = usingHeader ? loop.pinnedHeader : loop.pinnedRow, pin.row === row else { return nil }
        if usingHeader {
            var parent = loop.parent
            while let element = parent, element.passesRowModifiers { parent = element.parent }
            if parent?.kind == .forEach { return nil }
        }
        return loop.stickyViews(in: row).contains { $0 === child } ? pin.dy : nil
    }
}
