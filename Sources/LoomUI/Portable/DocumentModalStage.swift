import LoomCore
import LoomNavigation

extension LoomHost {
    func addHost(_ child: LoomHost, below sibling: LoomHost? = nil) {
        guard let parent = appKitView, let child = child.appKitView else { return }
        if let sibling = sibling?.appKitView {
            parent.addSubview(child, positioned: .below, relativeTo: sibling)
        } else {
            parent.addSubview(child)
        }
    }
}
