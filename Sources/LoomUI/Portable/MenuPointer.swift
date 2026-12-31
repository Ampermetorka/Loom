struct LoomOpeningRow<Row: Equatable> {
    private var under: Row?, left = false
    private let covered: Bool

    init(under: Row?, covered: Bool) {
        (self.under, self.covered) = (under, covered)
    }

    mutating func picks(_ row: Row?) -> Bool {
        if covered, under == nil { under = row }
        left = left || row != under
        return left && row != nil
    }
}

enum LoomMenuPointer {
    static func openingPressTarget<Level>(dragged: Bool, levels: [Level], contains: (Level) -> Bool,
                                          row: (Level) -> Int?) -> (Level, Int)? {
        guard dragged, let level = levels.last(where: contains), let row = row(level) else { return nil }
        return (level, row)
    }
}
