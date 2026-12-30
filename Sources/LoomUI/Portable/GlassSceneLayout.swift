enum GlassSurfaceMode {
    case none, baked, hosted, legacy

    init(glass: Bool, baked: @autoclosure () -> Bool, hosted: @autoclosure () -> Bool) {
        if !glass { self = .none }
        else if baked() { self = .baked }
        else { self = hosted() ? .hosted : .legacy }
    }

    enum Cleanup: Equatable {
        case baked, legacy, hosted
    }

    func clearUnused(_ clear: (Cleanup) -> Void) {
        if self != .baked { clear(.baked) }
        if self != .legacy { clear(.legacy) }
        if self != .hosted { clear(.hosted) }
    }
}
