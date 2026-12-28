import LoomGeometry

public class LoomLayoutState {
    #if LOOM_NO_SWIFT_ENGINE && LOOM_PORTABLE
    public private(set) var moveCount = 0
    #endif
    public let measurer: TextMeasurer
    public internal(set) final var measureCount = 0
    package internal(set) final var alternativeSwitchCount = 0
    public final var scale: CGFloat = 2, interfaceScale: CGFloat = 1
    public final var fractionalFrames = false
    public final var visibleResizeOnly = false, visibleReflowOnly = false, resizeMargin: CGFloat = 250
    public final var rightToLeft = false
    final var deferredResize: [Element] = []
    public final var holdsHiddenPages = false
    public final var hasDeferredResize: Bool { !deferredResize.isEmpty }
    public final var rowsResized = false
    public final func pagesToShape(in pager: Element) -> [Element] {
        guard holdsHiddenPages else { return pager.layoutChildren }
        return pager.layoutChildren.filter { pager.showsPage($0) }
    }
    public init(measurer: TextMeasurer) { self.measurer = measurer }
}

#if LOOM_NO_SWIFT_ENGINE
public typealias LoomHostLayout = LoomLayoutState
#else
public typealias LoomHostLayout = LayoutEngine
#endif

#if LOOM_NO_SWIFT_ENGINE && LOOM_PORTABLE
extension LoomLayoutState {
    private func page(_ runtime: LoomRuntime) -> LoomRustSession? {
        guard runtime.permitsPageSession else { return nil }
        return runtime.pageSession ?? LoomRustSession(runtime, text: measurer, settings: LoomRustSession.initialSurface)
    }

    public func measurePage(_ runtime: LoomRuntime, _ limit: CGSize) -> CGSize {
        guard let page = page(runtime) else { return .zero }
        measureCount &+= 1
        var reader = page.handle?.observe([.string("measure"), .double(limit.width.isFinite ? Double(limit.width) : -1), .double(limit.height.isFinite ? Double(limit.height) : -1)])
        return reader?.size() ?? .zero
    }

    package func placePage(_ runtime: LoomRuntime, in size: CGSize) -> Bool {
        let surface: [Value] = [.double(size.width), .double(size.height), .double(LoomHostClock.now), .double(interfaceScale), .double(scale), .int(rightToLeft ? 2 : 0), .null, .int(1)]
        guard let page = page(runtime), page.render(surface, []) else { return false }
        measureCount &+= 1
        moveCount &+= 1
        return page.adoptFrames(runtime)
    }
}

extension LoomRustSession {
    package func adoptFrames(_ runtime: LoomRuntime) -> Bool {
        guard var frames = handle?.observe([.string("hostFrames")]) else { return false }
        runtime.restoreDeferredFlush()
        _ = runtime.flush()
        return runtime.root.adoptPageFrames(&frames, runtime: runtime) && frames.isAtEnd
    }
}
#endif
