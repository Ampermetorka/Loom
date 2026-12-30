package enum LoomScrollPlane {
    package enum Move: Equatable {
        case below(Int)
        case top
    }

    package static func move(from index: Int, below ceiling: Int?, count: Int) -> Move? {
        guard let ceiling else { return index == count - 1 ? nil : .top }
        return index == ceiling - 1 ? nil : .below(ceiling)
    }
}
