import Foundation
import LoomCore

public final class DrawingWatch {
    #if LOOM_CAPTURE
    public private(set) var samples: [String: [Double]] = [:]

    func sample(_ e: Element, _ frame: CGRect, _ alpha: Double) {
        guard samples.count < 512 else { return }
        var owner = e.parent
        while e.style.id.isEmpty, let current = owner, current.style.id.isEmpty { owner = current.parent }
        let id = e.style.id.isEmpty ? "@\(owner?.style.id ?? "").\(e.node).\(e.kind)" : e.style.id
        samples[id] = [frame.minX, frame.minY, frame.width, frame.height, alpha]
    }
    #endif

    public init() {}

    func begin() {
        #if LOOM_CAPTURE
        samples.removeAll(keepingCapacity: true)
        #endif
    }
}
