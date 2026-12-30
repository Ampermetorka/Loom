import LoomCore

struct Spark: Equatable {
    var x = 0.0, y = 0.0, scale = 1.0, turn = 0.0
    var ink = Ink.clear
}

struct PausableTime {
    private(set) var now = 0.0
    private var delay = 0.0
    private var runs = true

    mutating func move(to time: Double, runs: Bool) {
        if runs && !self.runs { delay = time - now }
        if runs { now = time - delay }
        self.runs = runs
    }
}

final class ParticleOverlay {
    weak var owner: Element?
    var turn = 0
    var dust: MediaDust?

    init(_ owner: Element) { self.owner = owner }
}
