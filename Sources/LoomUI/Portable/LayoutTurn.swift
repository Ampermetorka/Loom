import LoomCore
import LoomNavigation

public extension LoomNavigationStage {
    static func turnPages(rightToLeft on: Bool) {
        guard rightToLeft != on else { return }
        rightToLeft = on
        for view in LoomView.liveViews.live { view.applyLayoutDirection() }
        #if os(macOS) && !LOOM_PORTABLE
        for owner in LoomRustSession.owners { (owner as? LoomMacPageView)?.userInterfaceLayoutDirection = on ? .rightToLeft : .leftToRight }
        #endif
        for split in LoomView.liveSplits.live { split.needsLayout = true }
        for section in LoomView.liveSections.live { section.view.needsLayout = true }
    }
}

extension LoomView {
    static let environmentDirectionSlot = "env.rtl"
    private(set) static var liveViews = LoomWeakSet<LoomView>()
    static var liveSplits = LoomWeakSet<LoomSplit>()
    static var liveSections = LoomWeakSet<LoomSections>()

    @_spi(LoomDesktop) public static func flightViews(in window: LoomHostWindow) -> [LoomView] {
        liveViews.live.filter { $0.window === window && $0.runtime.document.hasFlights }
    }

    public static var interfaceRightToLeft: Bool { LoomNavigationStage.rightToLeft }

    public static func setInterfaceRightToLeft(_ on: Bool) { LoomNavigationStage.turnPages(rightToLeft: on) }

    func registerLiveView() {
        LoomView.liveViews.insert(self)
        applyLayoutDirection()
    }

    func syncEnvironmentDirection() {
        guard layoutEngine.rightToLeft || runtime.value(of: LoomView.environmentDirectionSlot) == .bool(true) else { return }
        runtime.set(LoomView.environmentDirectionSlot, .bool(layoutEngine.rightToLeft))
    }

    func applyLayoutDirection() {
        if turnLayout(rightToLeft: isRightToLeftLayout), committed { forceUpdate() }
    }

    func turnLayout(rightToLeft: Bool) -> Bool {
        guard layoutEngine.rightToLeft != rightToLeft else { return false }
        layoutEngine.rightToLeft = rightToLeft
        syncEnvironmentDirection()
        runtime.root.invalidateSubtreeLayout()
        return true
    }
}
