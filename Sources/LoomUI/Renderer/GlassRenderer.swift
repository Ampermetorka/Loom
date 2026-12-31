import CLoomHost

final class GlassRenderer {
    var send: ([UInt8]) -> Bool = { loom_glass_paint($0, $0.count) }
    var keyWindow: () -> Bool = { GlassHost.capturing || RenderWindows.current.isActive }
    private(set) var contentCaptures = 0
    private(set) var contentBuilds = 0

    var enabled: Bool { GlassSetting.active == .gpui }
}
