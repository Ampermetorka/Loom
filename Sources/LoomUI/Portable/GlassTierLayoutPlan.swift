import Foundation
import LoomCore
import LoomGeometry

enum LoomGlassTierLayoutPlan {
    static let tierLimit = 3
    static let poolLimit = 16

    static func canAllocateTier(existingCount: Int) -> Bool {
        existingCount < tierLimit
    }

    static func shouldPoolTier(poolCount: Int) -> Bool {
        poolCount < poolLimit
    }
}
