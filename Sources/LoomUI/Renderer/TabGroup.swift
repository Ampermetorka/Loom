import CLoomHost
import Foundation
import LoomCore
#if os(Linux) || os(Android) || os(Windows)
import LoomUI

extension Screen {
    var stillsTabs: Bool { hostingView == nil ? reducesMotion : LoomTabGroup.reduceMotion() }
    var tabEventTime: Double { hostingView == nil ? clock.now : clock.now + LoomTabGroup.eventTime() - LoomTabGroup.now() }
}
#else
extension Screen {
    var stillsTabs: Bool { reducesMotion }
    var tabEventTime: Double { clock.now }
}
#endif

enum TabGroup {
    static var holdHand: (Bool) -> Void = { RenderWindows.current.hold(cursor: $0 ? UInt32(LOOM_CURSOR_CLOSED_HAND) : nil) }

    #if os(Linux) || os(Android) || os(Windows)
    static var lensEnabled: () -> Bool = { LoomTabGroup.lensEnabled() }
    #else
    static var lensEnabled: () -> Bool = { true }
    #endif

    struct Marker {
        let frame: CGRect
        let pill: Double
        let plates: [(frame: CGRect, radius: CGFloat, opacity: Double)]
        let moves: Bool
    }
}
