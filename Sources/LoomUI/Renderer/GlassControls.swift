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
