import CLoomBridge
import Foundation

enum LoomImageScopeExit: UInt8 {
    case stays, releases, lingers
}

typealias LoomScopedImagePolicy = LoomImageStoragePolicy

extension LoomScopedImagePolicy {
    init(countLimit: Int, byteLimit: Int, volatileByteLimit: Int?, idleTimeout: TimeInterval, closedScopeGrace: TimeInterval, volatileAfter: TimeInterval, sweepInterval: TimeInterval) {
        self.init(countLimit: countLimit, byteLimit: byteLimit, volatileByteLimit: volatileByteLimit ?? loom_image_volatile_limit(byteLimit),
                  idleTimeout: idleTimeout, closedScopeGrace: closedScopeGrace, volatileAfter: volatileAfter, sweepInterval: sweepInterval)
    }

    func removal(lastUsed: TimeInterval = 0, orphanedAt: TimeInterval? = nil, now: TimeInterval = 0, count: Int = 0, cost: Int = 0, parked: Int = 0, resident: Bool = false, before other: TimeInterval? = nil, used: TimeInterval = 0) -> LoomImageRemoval {
        loom_image_expired(self, lastUsed, orphanedAt != nil, orphanedAt ?? 0, now, count, cost, parked, resident, other != nil, used)
    }

    func timing(_ earliest: TimeInterval = .infinity, lastUsed: TimeInterval = 0, orphanedAt: TimeInterval? = nil, isPurged: Bool = false, parks: Bool = false, now: TimeInterval = 0, hasSampleBuffer: Bool = false, rejected: Bool = false) -> LoomImageTiming {
        loom_image_due(self, earliest, lastUsed, orphanedAt != nil, orphanedAt ?? 0, isPurged, parks, now, hasSampleBuffer, rejected)
    }

    func keepsTimer(scheduledAt: TimeInterval?, target: TimeInterval) -> Bool {
        loom_image_keeps_timer(scheduledAt != nil, scheduledAt ?? 0, target)
    }

    func exit(remainingScopes: Int) -> LoomImageScopeExit {
        LoomImageScopeExit(rawValue: loom_image_scope_exit(self, remainingScopes)) ?? .stays
    }
}

enum LoomImageRegions {
    static func pack(_ lengths: [Int], limit: Int) -> [Range<Int>] {
        var ends = lengths
        let count = loom_image_regions(&ends, ends.count, limit)
        return (0..<count).map { ($0 == 0 ? 0 : ends[$0 - 1])..<ends[$0] }
    }
}
