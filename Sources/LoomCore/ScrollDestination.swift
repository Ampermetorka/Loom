import Foundation
import LoomBridge

package extension LoomBridgeObject {
    func enqueueScroll(_ id: String, kind: UInt8, anchor: String = "", value: CGFloat = 0, animated: Bool, duration: Double = .nan) -> Bool {
        observe([.string("scrollEnqueue"), .string(id), .int(Int(kind)), .string(anchor), .double(Double(value)), .bool(animated), .double(duration), .bool(true)]) != nil
    }

    func previewScroll(_ id: String, kind: UInt8, anchor: String = "", value: CGFloat = 0, animated: Bool = false, duration: Double = .nan) -> (edge: Double, scroll: Int, identity: UInt64, offset: Double, sticksToBottom: Bool)? {
        guard var r = observe([.string("scrollEnqueue"), .string(id), .int(Int(kind)), .string(anchor), .double(Double(value)), .bool(animated), .double(duration), .bool(false)]),
              let edge = r.double(), let scroll = r.count() else { return nil }
        if r.isAtEnd { return (edge, scroll, .max, 0, false) }
        guard let identity = r.integer(8), let offset = r.double(), let sticks = r.byte(), r.isAtEnd else { return nil }
        return (edge, scroll, identity, offset, sticks != 0)
    }
}

public extension LoomScrollRequest {
    func resolveTarget(target: Element? = nil, in runtime: LoomRustSession, find: (String) -> Element?, onRealized: (Element) -> Void) -> Element? {
        var found = target ?? find(id)
        var row: Element?
        while found == nil, let created = runtime.realizeRow(withId: id, in: row) {
            onRealized(created)
            found = find(id)
            row = created
        }
        guard let element = found, !sequence(first: element, next: { $0.parent }).contains(where: { $0.style.hidden }) else { return nil }
        return element
    }

    func destination(in runtime: LoomRustSession) -> (scroll: Element, offset: CGFloat, sticksToBottom: Bool)? {
        guard let page = runtime.pageSession?.handle,
              let jump = enqueue({ page.previewScroll($0, kind: $1, anchor: $2, value: $3, animated: $4, duration: $5) }),
              jump.identity != .max, let scroll = runtime.projectedElement(instance: jump.identity) else { return nil }
        return (scroll, CGFloat(jump.offset), jump.sticksToBottom)
    }
}
