public final class DrawingWatch {
    #if LOOM_CAPTURE
    public private(set) var samples: [String: [Double]] = [:]
    #endif

    public init() {}

    func begin() {
        #if LOOM_CAPTURE
        samples.removeAll(keepingCapacity: true)
        #endif
    }
}
