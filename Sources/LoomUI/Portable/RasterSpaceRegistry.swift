import Foundation
import LoomGeometry

struct LoomRasterSpaceRegistry<Space: AnyObject & Equatable> {
    let defaultSpace: Space
    let capacity: Int
    private(set) var known: [Space]

    init(defaultSpace: Space, capacity: Int = 16) {
        self.defaultSpace = defaultSpace
        self.capacity = max(1, capacity)
        self.known = [defaultSpace]
    }

    mutating func canonical(_ space: Space?, isRGB: Bool) -> Space {
        guard let space, isRGB else { return defaultSpace }
        if let hit = known.first(where: { $0 === space }) ?? known.first(where: { $0 == space }) {
            return hit
        }
        if known.count >= capacity {
            known.removeLast()
        }
        known.append(space)
        return space
    }
}

enum LoomRasterSpacePlan {
    static let maxChromaticPixels = 1 << 20

    static func canSampleChromaticPixels(width: Int, height: Int) -> Bool {
        width > 0 && height > 0 && width <= maxChromaticPixels / height
    }

    static func chromaticRowBytes(width: Int) -> Int {
        width * 4
    }

    static func isChromaticComponents(_ components: [CGFloat]?) -> Bool {
        guard let c = components, c.count >= 3 else { return false }
        return LoomRasterSpace.isChromatic(red: Double(c[0]), green: Double(c[1]), blue: Double(c[2]))
    }
}
