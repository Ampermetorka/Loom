import Foundation
import LoomCore
import LoomCoreAnimationCA

extension LoomTabGroup {
    public static func install() {}
}

extension LoomRustPage {
    var holdsTab: Bool {
        guard var reply = observe([.string("tabState")]) else { return false }
        return (reply.byte() ?? 0) & 1 != 0
    }
}

extension LoomView {
    var holdsTab: Bool {
        rustPress && runtime.document.meta["tabGroup"] != nil && rustPage?.holdsTab == true
    }

    func glowTabs() {
        guard let page = rustPage, let id = runtime.document.meta["tabGroup"]?.asString, var reply = page.observe([.string("tabGlow")]),
              let pressed = reply.byte(), let x = reply.double(), let y = reply.double(),
              let bar = page.pane(id), pressed != 0 || bar.surface?.metalGlass?.glowsOnly == true else { return }
        renderer.metalPress(bar, local: CGPoint(x: x, y: y), tracking: pressed != 0, glow: LoomGlassTouchPlan.barGlow(height: Double(bar.bounds.height)))
    }
}
