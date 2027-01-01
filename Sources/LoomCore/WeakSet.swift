public struct LoomWeakSet<Member: AnyObject> {
    private struct Box { weak var member: Member? }

    private var boxes: [ObjectIdentifier: Box] = [:]
    private var limit = 16

    public init() {}

    public var live: [Member] { boxes.values.compactMap { $0.member } }

    public mutating func insert(_ member: Member) {
        if boxes.count >= limit {
            boxes = boxes.filter { $0.value.member != nil }
            limit = max(16, boxes.count * 2)
        }
        boxes[ObjectIdentifier(member)] = Box(member: member)
    }

    public mutating func remove(_ member: Member) { boxes[ObjectIdentifier(member)] = nil }

    public func contains(_ member: Member) -> Bool { boxes[ObjectIdentifier(member)]?.member === member }
}
