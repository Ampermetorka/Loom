import LoomApp; import LoomCore

public final class LoomImageCache<Key: Hashable> {
    private struct Entry {
        let image: LoomPixelImage?
        let bytes: Int
        let owned: Bool
        weak var owner: AnyObject?
    }
    private var entries: [Key: Entry] = [:]
    private var order: [Key] = []
    private var head = 0
    private var ownedSets = 0
    private(set) var bytes = 0
    let byteLimit: Int
    let countLimit: Int

    public init(byteLimit: Int, countLimit: Int) {
        self.byteLimit = byteLimit
        self.countLimit = countLimit
    }

    var count: Int { entries.count }
    var keys: [Key] { Array(entries.keys) }

    public func get(_ key: Key, owner: AnyObject? = nil) -> LoomPixelImage?? {
        guard let entry = entries[key] else { return nil }
        if entry.owned {
            guard let current = entry.owner else { return nil }
            if let owner = owner, current !== owner { return nil }
        } else if owner != nil {
            return nil
        }
        return .some(entry.image)
    }

    public func set(_ key: Key, _ image: LoomPixelImage?, owner: AnyObject? = nil) {
        set(key, image, bytes: image?.rasterByteCount ?? 0, owner: owner)
    }

    func reserve(_ key: Key, bytes: Int, owner: AnyObject?) {
        set(key, nil, bytes: bytes, owner: owner)
    }

    private func set(_ key: Key, _ image: LoomPixelImage?, bytes size: Int, owner: AnyObject?) {
        if let old = entries.updateValue(Entry(image: image, bytes: size, owned: owner != nil, owner: owner), forKey: key) {
            bytes -= old.bytes
        } else {
            order.append(key)
        }
        bytes += size
        if owner != nil {
            ownedSets += 1
            if ownedSets >= 256 {
                ownedSets = 0
                removeOrphans()
            }
        }
        while (bytes > byteLimit || entries.count > countLimit) && head < order.count {
            let k = order[head]
            head += 1
            if let e = entries.removeValue(forKey: k) { bytes -= e.bytes }
        }
        if head > 256 && head * 2 > order.count {
            order.removeFirst(head)
            head = 0
        }
    }

    func removeOrphans() {
        var removed = false
        for (key, entry) in entries where entry.owned && entry.owner == nil {
            entries[key] = nil
            bytes -= entry.bytes
            removed = true
        }
        guard removed else { return }
        order = order[head...].filter { entries[$0] != nil }
        head = 0
    }

    func remove(where match: (Key) -> Bool) {
        var destination = head
        for i in head..<order.count {
            let key = order[i]
            if match(key) {
                if let entry = entries.removeValue(forKey: key) { bytes -= entry.bytes }
            } else {
                if i != destination { order[destination] = key }
                destination += 1
            }
        }
        if destination < order.count { order.removeLast(order.count - destination) }
    }

    public func removeAll() {
        entries.removeAll()
        order.removeAll()
        head = 0
        bytes = 0
    }
}
