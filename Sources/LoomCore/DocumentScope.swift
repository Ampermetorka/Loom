import CLoomBridge
import Foundation
import LoomBridge

public final class LoomDocumentScope {
    public static let events = LoomStandardLibrary.declared("events")
    public static let journal = LoomStandardLibrary.declared("journal")
    private struct Destination { weak var runtime: LoomRustSession? }
    private let lock = NSLock()
    let handle: LoomBridgeObject?
    private var destinations: [Destination] = []
    private var scheduled = false

    public init() {
        let packet = [UInt8]("LPS1".utf8) + LoomRustPacket(.list([.string("documentScope")]), compact: true).bytes
        handle = try? LoomBridgeObject(loom_page_advance(0, packet, packet.count))
    }

    public var journalEntries: [String] {
        guard let handle, var reader = handle.observe([.string("journalEntries")]), let count = reader.count() else { return [] }
        return (0 ..< count).compactMap { _ in reader.text() }
    }

    public func attach(_ runtime: LoomRustSession) -> Bool {
        guard Thread.isMainThread, let handle, runtime.documentScope == nil || runtime.documentScope === self,
              handle.use({ var reply = runtime.request([.string("attachScope"), .int(Int(truncatingIfNeeded: $0))]); return reply?.byte() == 1 }) else { return false }
        lock.withLock {
            destinations.removeAll { $0.runtime == nil }
            if !destinations.contains(where: { $0.runtime === runtime }) { destinations.append(Destination(runtime: runtime)) }
            runtime.documentScope = self
        }
        return true
    }

    public func detach(_ runtime: LoomRustSession) {
        guard Thread.isMainThread, runtime.documentScope === self else { return }
        if runtime.handle != nil { handle?.use { _ = runtime.request([.string("detachScope"), .int(Int(truncatingIfNeeded: $0))]) } }
        lock.withLock {
            destinations.removeAll { $0.runtime == nil || $0.runtime === runtime }
            runtime.documentScope = nil
        }
    }

    public func libraries(from host: LoomLibraries = .standard, grants: Set<String> = []) -> LoomLibraries {
        let libraries = host.granted(grants.subtracting(["events.send", "journal.print"]))
        libraries.declare(Self.events); libraries.declare(Self.journal)
        libraries.implementAction("events.send") { _, _ in }; libraries.implementAction("journal.print") { _, _ in }
        libraries.documentScope = self
        return libraries
    }

    func scheduleDelivery() {
        guard lock.withLock({ defer { scheduled = true }; return !scheduled }) else { return }
        DispatchQueue.main.async { [weak self] in self?.deliver() }
    }

    private func deliver() {
        guard let handle else { return }
        let destinations = lock.withLock { scheduled = false; self.destinations.removeAll { $0.runtime == nil }; return self.destinations }
        let packet = [UInt8]("LPS1".utf8) + LoomRustPacket(.list([.string("takeScopeMessages")]), compact: true).bytes
        let answer = handle.use { loom_page_advance($0, packet, packet.count) }
        guard answer.state == LOOM_BRIDGE_DONE, answer.length > 0, let batch = try? LoomBridgeObject(answer) else { return }
        for index in 0 ..< answer.length {
            for destination in destinations where destination.runtime?.documentScope === self { destination.runtime?.deliverScopeMessage(batch, index: index) }
        }
    }
}
