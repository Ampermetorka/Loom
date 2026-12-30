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
}
