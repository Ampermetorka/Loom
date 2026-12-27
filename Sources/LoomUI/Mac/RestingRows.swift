import LoomCore

struct LoomRestingRows {
    private(set) var isOn = false
    private var resting = Set<ObjectIdentifier>()
    private var awake = Set<ObjectIdentifier>()

    var isEmpty: Bool { resting.isEmpty && awake.isEmpty }

    mutating func turn(on: Bool) { isOn = on; awake.removeAll() }

    mutating func forget(_ row: Element) {
        guard !isEmpty else { return }
        resting.remove(ObjectIdentifier(row))
        awake.remove(ObjectIdentifier(row))
    }

    mutating func rest(_ row: Element) { resting.insert(ObjectIdentifier(row)) }
    mutating func stayAwake(_ row: Element) { awake.insert(ObjectIdentifier(row)) }

    func rests(_ row: Element) -> Bool { resting.contains(ObjectIdentifier(row)) }
    func isAwake(_ row: Element) -> Bool { !awake.isEmpty && awake.contains(ObjectIdentifier(row)) }

    static func isRow(_ e: Element) -> Bool { e.kind == .group && e.parent?.kind == .forEach && (e.parent?.isLazy == true || row(of: e) === e) }

    static func row(of element: Element) -> Element? {
        var outer: Element?, listRow: Element?
        for row in sequence(first: element, next: { $0.parent }) where row.kind == .group && row.parent?.kind == .forEach {
            outer = row
            if row.parent?.isLazy == true { listRow = row }
        }
        return listRow ?? outer
    }

    static func needsNoLayer(_ element: Element) -> Bool {
        switch element.kind {
        case .vstack, .hstack, .zstack, .grid, .wrap, .group, .conditional, .forEach, .bind, .fits, .text, .image, .svg, .spacer, .divider, .button, .rect, .circle, .spinner: break
        default: return false
        }
        guard !element.isLazy, !element.isPager else { return false }
        guard element.hasExtendedStyle else { return true }
        let style = element.style
        return !style.belowNatives && !style.aboveNatives && style.flightSource.isEmpty && style.flightTargetId == nil
    }

    static func settle(_ element: Element) {
        element.touched = false
        element.dirty = []
        element.rendered = true
        for child in element.children where isFresh(child) { settle(child) }
    }

    static func isFresh(_ element: Element) -> Bool { element.touched || !element.rendered || !element.dirty.isEmpty }
}

extension Renderer {
    func leavesUndrawn(_ row: Element) -> Bool {
        guard !walkingPin, lifted == nil, row.parent?.pinnedRow?.row !== row, !restingRows.isAwake(row), needsNoLayers(row, onlyFresh: restingRows.rests(row)) else {
            if restingRows.rests(row) { detach(row) }
            return false
        }
        if !restingRows.rests(row) {
            if row.children.contains(where: { $0.rendered || $0.renderObject != nil }) { detach(row) }
            restingRows.rest(row)
        }
        LoomRestingRows.settle(row)
        return true
    }

    func needsNoLayers(_ element: Element, onlyFresh: Bool) -> Bool {
        LoomRestingRows.needsNoLayer(element) && !isHostedElsewhere(element)
            && element.children.allSatisfy { onlyFresh && !LoomRestingRows.isFresh($0) || needsNoLayers($0, onlyFresh: onlyFresh) }
    }

    func restRows(_ on: Bool, in root: Element) {
        guard restingRows.isOn != on else { return }
        restingRows.turn(on: on)
        func visit(_ element: Element) {
            if LoomRestingRows.isRow(element) {
                if on { _ = leavesUndrawn(element) } else if restingRows.rests(element) {
                    detach(element)
                    element.touchToRoot()
                }
            }
            element.children.forEach(visit)
        }
        visit(root)
    }

    func wake(_ element: Element) -> Bool {
        guard restingRows.isOn, let row = LoomRestingRows.row(of: element), restingRows.rests(row) else { return false }
        detach(row)
        restingRows.stayAwake(row)
        row.touchToRoot()
        return true
    }
}
