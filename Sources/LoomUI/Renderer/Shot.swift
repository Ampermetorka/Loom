import Foundation
import LoomCore

public enum Shot {
    public private(set) static var start: Double?
    static var uptime: Double { start ?? LoomHostClock.now }
    static var wall: Double { start == nil ? Date().timeIntervalSince1970 : ((birth + clock.now) * 100_000).rounded() / 100_000 }
    static var passed: Double { start == nil ? 0 : LoomHostClock.now - began }
    private static var began = 0.0
    private static var birth = 0.0
    private static var clock = Clock()

    public static func begin(at start: Double = 1, date: Double = Date().timeIntervalSince1970.rounded(.down), drivesTimers: Bool) {
        GlassHost.capturing = true
        Self.start = start
        began = LoomHostClock.now
        birth = date - RenderWindows.ahead
        clock = Clock()
        clock.advance(to: RenderWindows.ahead)
        LoomStandardLibrary.wallTime = drivesTimers ? { wall } : nil
    }

    public static func advance(to time: Double) {
        if start != nil { clock.advance(to: time) }
    }

    public static func end() {
        (start, LoomStandardLibrary.wallTime, GlassHost.capturing) = (nil, nil, false)
        clock = Clock()
    }
}
