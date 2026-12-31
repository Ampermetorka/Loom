import Foundation
import LoomUI

enum BodyPointer: Int { case down = 4, drag, up, cancel }

extension Screen {
    public var effectBudget: LoomEffectBudget? { hostingView?.effectBudget }

    func setPhysicsBudget() -> Bool {
        runtime.setPhysicsBudget(effectBudget, focused: painter.isActive() && painter.keyWindow(), visible: loomIsVisible)
    }

    @discardableResult func bodyPointer(_ phase: BodyPointer, _ p: CGPoint) -> Bool {
        guard drawsRustPage, painter.bodies != nil else { return false }
        return hostedPage?.physicsPointer(phase.rawValue, p) == true
    }
}
