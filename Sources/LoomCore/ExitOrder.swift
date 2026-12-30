public extension LoomExitLifting {
    static func views(in block: Element, leavingBy side: LoomTransition.Side, isShown: (Element) -> Bool) -> [(element: Element, side: LoomTransition.Side)] {
        guard used, !side.isImmediate else { return [] }
        var found: [(element: Element, side: LoomTransition.Side)] = []
        func visit(_ parent: Element) {
            for child in parent.children {
                if let own = LoomTransition(child.style.transition).exit, own.lifts, own.blurRadius != nil, isShown(child) {
                    found.append((child, own))
                } else {
                    visit(child)
                }
            }
        }
        visit(block)
        return found
    }
}
