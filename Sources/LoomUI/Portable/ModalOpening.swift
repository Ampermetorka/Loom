struct ModalMorphStart<Source, Snapshot> {
    let source: Source?
    let snapshot: Snapshot?

    init(
        source given: Source?,
        snapshot: Snapshot?,
        searches: Bool,
        current: @autoclosure () -> Source?,
        owner: @autoclosure () -> Source?,
        pending: @autoclosure () -> Snapshot?
    ) {
        if let given {
            source = given
            self.snapshot = nil
        } else if searches, snapshot == nil {
            source = current() ?? owner()
            self.snapshot = source == nil ? pending() : nil
        } else {
            source = nil
            self.snapshot = snapshot
        }
    }
}
