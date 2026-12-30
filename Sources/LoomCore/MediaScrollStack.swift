package protocol LoomMediaStackHost: AnyObject {
    associatedtype Item: AnyObject
    var stackedItems: [Item] { get }
    var overlayItem: Item? { get }
    func holds(_ item: Item) -> Bool
    func place(_ item: Item, below ceiling: Item?)
}

package final class LoomMediaScrollStack {
    private var placingMedia = false

    package init() {}

    package func add<Host: LoomMediaStackHost>(media item: Host.Item, to host: Host) {
        placingMedia = true
        defer { placingMedia = false }
        host.place(item, below: host.overlayItem.flatMap { host.holds($0) ? $0 : nil })
    }

    package func added<Host: LoomMediaStackHost>(to host: Host) {
        guard !placingMedia, let overlay = host.overlayItem, host.holds(overlay), host.stackedItems.last !== overlay else { return }
        host.place(overlay, below: nil)
    }
}
