import Foundation

struct LoomLensPlan: Equatable {
    let frame: CGRect
    let progress: CGFloat
    let scale: CGFloat
    var canvas = CGSize.zero
    var showsSurface = false
    var closes = false
    var renderBounds = CGRect.zero
    var maskBounds = CGRect.zero
    var cornerRadius: CGFloat = 0
}

extension LoomLensPlan {
    init?(flags: UInt32, frame: CGRect, progress: CGFloat, scale: CGFloat, renderBounds: CGRect, maskBounds: CGRect, cornerRadius: CGFloat) {
        guard flags & 1 != 0 else { return nil }
        self.init(frame: frame, progress: progress, scale: scale, showsSurface: flags & 2 != 0, closes: flags & 4 != 0,
                  renderBounds: renderBounds, maskBounds: maskBounds, cornerRadius: cornerRadius)
    }
}

struct LoomLensChange {
    let previous: LoomLensPlan?
    let next: LoomLensPlan

    var openingFrame: CGRect { previous?.frame ?? next.frame }
    var openingProgress: CGFloat { previous?.progress ?? 0 }
}

struct LoomLensStage {
    private(set) var state: LoomLensPlan?

    mutating func advance(to next: LoomLensPlan) -> LoomLensChange? {
        guard next != state else { return nil }
        let change = LoomLensChange(previous: state, next: next)
        state = next
        return change
    }

    mutating func reset() {
        state = nil
    }
}
