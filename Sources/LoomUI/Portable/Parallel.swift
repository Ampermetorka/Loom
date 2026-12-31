import Foundation

enum LoomParallel {
    private final class Slot<T> {
        var value: T?
    }

    static func mapOffMain<T>(_ count: Int, queue: DispatchQueue, _ body: @escaping (Int) -> T?) -> [T?] {
        guard count > 0 else { return [] }
        if count == 1 {
            let slot = Slot<T>()
            let group = DispatchGroup()
            queue.async(group: group, qos: .userInteractive, flags: .enforceQoS) {
                slot.value = body(0)
            }
            group.wait()
            return [slot.value]
        }
        let slots = (0..<count).map { _ in Slot<T>() }
        let group = DispatchGroup()
        queue.async(group: group, qos: .userInteractive, flags: .enforceQoS) {
            DispatchQueue.concurrentPerform(iterations: count) { i in slots[i].value = body(i) }
        }
        group.wait()
        return slots.map { $0.value }
    }
}
