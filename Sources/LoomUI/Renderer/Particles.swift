import LoomCore

struct Spark: Equatable {
    var x = 0.0, y = 0.0, scale = 1.0, turn = 0.0
    var ink = Ink.clear
}

final class ParticleOverlay {
    weak var owner: Element?
    var turn = 0

    init(_ owner: Element) { self.owner = owner }
}
