import LoomCore

extension Painter {
    static let glassFrame = 1.0 / 120

    func answersWithGlass(_ e: Element) -> Bool { !reducesMotion && LoomGlassTouchPlan.target(e) != nil }
}
