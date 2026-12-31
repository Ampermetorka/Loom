#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomNavigation

public final class LoomSurfaceGradientSpaces: LoomGradientSpaceStore {
    private var spaces: [String: (offset: CGFloat, color: (CGFloat) -> LoomColor, generation: Int)] = [:]
    private var version = 0

    package var revision: (version: Int, count: Int) { (version, spaces.count) }
    package var registrations: [(name: String, offset: CGFloat, generation: Int)] {
        spaces.map { ($0.key, $0.value.offset, $0.value.generation) }
    }
    package func color(in name: String) -> ((CGFloat) -> LoomColor)? { spaces[name]?.color }

    func set(_ name: String, offset: CGFloat, color: @escaping (CGFloat) -> LoomColor) {
        version &+= 1
        spaces[name] = (offset, color, version)
    }

    func move(_ name: String, offset: CGFloat) -> Bool {
        guard let space = spaces[name], space.offset != offset else { return false }
        version &+= 1
        spaces[name]?.offset = offset
        return true
    }

    func remove(_ name: String) -> Bool { spaces.removeValue(forKey: name) != nil }
}

extension LoomView {
    var gradientSpaceStore: LoomGradientSpaceStore { gradientSpaces }
    func gradientSpaceDidChange(_ name: String) { LoomHostMotion.requestFrame(in: window, reason: 143) }
}
#endif
