package enum LoomResidualCurve {
    package static func spring(mass m: Double, stiffness k: Double, damping c: Double, velocity v0: Double, at t: Double) -> Double {
        guard m > 0, k > 0 else { return 1 }
        return 1 - LoomAnimationTiming.springRemaining(omega: (k / m).squareRoot(), damping: c / (2 * (k * m).squareRoot()), velocity: v0, at: t)
    }
}
