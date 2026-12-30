import Foundation
import LoomBridge
import LoomCore

public struct LoomRenderedTextID: Hashable {
    let generation: UUID, index: Int
}

public struct LoomRenderedTextSegment {
    public let id: LoomRenderedTextID, text: String, sourceRange: NSRange
}

public struct LoomRenderedTextMatch: Hashable {
    public let segmentID: LoomRenderedTextID, range: NSRange
    var place: [Value] { [.int(segmentID.index), .int(range.location), .int(range.length)] }
}

extension LoomRenderedTextMatch {
    init?(_ reply: inout LoomRustReader, in snapshot: LoomRenderedTextSnapshot) {
        guard let index = reply.count(), let start = reply.count(), let length = reply.count() else { return nil }
        self.init(segmentID: LoomRenderedTextID(generation: snapshot.generation, index: index), range: NSRange(location: start, length: length))
    }
}

public struct LoomRenderedTextSnapshot {
    public enum Omission: Hashable {
        case pendingUpdate, unrealizedContent, unsupportedContent, limitExceeded
    }

    public let generation: UUID
    public let segments: [LoomRenderedTextSegment], omissions: Set<Omission>
    var texts: (page: LoomBridgeObject, generation: Int)?
    public var isComplete: Bool { omissions.isEmpty }

    public func matches(_ query: String) -> [LoomRenderedTextMatch] {
        guard !query.isEmpty, let texts, var reply = texts.page.observe([.string("findMatches"), .int(texts.generation), .string(query)]) else { return [] }
        var matches: [LoomRenderedTextMatch] = []
        while let match = LoomRenderedTextMatch(&reply, in: self) { matches.append(match) }
        return matches
    }
}
