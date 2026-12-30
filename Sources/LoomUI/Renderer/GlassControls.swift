import CLoomHost
import Foundation
import LoomCore

enum GlassClock {
    static var override: (() -> Double)?
    static var frameTime = 0.0
    private static var stamp = LoomHostClock.now

    static func frame(_ time: Double) {
        frameTime = time
        stamp = LoomHostClock.now
    }

    static func now() -> Double {
        if let override { return override() }
        if GlassHost.capturing { return frameTime }
        return frameTime + LoomHostClock.now - stamp
    }
}

struct ThumbLens {
    typealias Look = (frame: CGRect, size: CGSize, optics: Double, lift: Double, moves: Bool)
    private var glass: LoomGlassLensSprings?
    private var goal: LoomThumbLensPose?
    private var opacity = Track(1.0)

    var isInstalled: Bool { glass != nil }

    mutating func aim(_ pose: LoomThumbLensPose, _ fade: LoomCurve?, animated: Bool, at time: Double) {
        if glass == nil {
            guard pose.isLifted else { return }
            glass = LoomGlassLensSprings()
            glass?.place(pose.start, progress: 0)
        }
        if goal?.frame != pose.frame || goal?.isLifted != pose.isLifted {
            goal = pose
            if animated { glass?.move(to: pose.frame, progress: Double(pose.progress), receipt: time) }
            else { glass?.place(pose.frame, progress: Double(pose.progress)) }
        }
        _ = opacity.aim(Double(pose.thumbOpacity(covered: true)), fade, at: time)
    }

    mutating func look(at time: Double) -> (glass: Look, thumb: Double, moves: Bool)? {
        guard let look = glass?.presentation(at: time) else { return nil }
        let moves = look.moves || opacity.moves(at: time)
        guard moves || look.optics > 0.001 else {
            self = ThumbLens()
            return nil
        }
        return (look, opacity.value(at: time), moves)
    }
}
