import CLoomHost
import Foundation
import LoomCore

public enum GlassBackend: String {
    case gpui, flat
}

public enum GlassSetting {
    public static var requested: GlassBackend?
    static var environment = ProcessInfo.processInfo.environment["LOOM_GLASS"].flatMap(GlassBackend.init)
    static var renderer = ProcessInfo.processInfo.environment["GPUI_RENDERER"]
    static var supported: () -> Bool = { loom_glass_supported() }
    static var isSoftware: () -> Bool = { loom_renderer_is_software() }

    static var systemReducesTransparency = false
    static var reducesTransparency: Bool { systemReducesTransparency || isSoftware() && !choosesGlass }

    private static var choosesGlass: Bool { (requested ?? environment).map { $0 == .gpui } ?? (renderer == "wgpu") }

    static var wanted: GlassBackend { requested ?? environment ?? .gpui }
    static var active: GlassBackend { blurs && supported() ? .gpui : .flat }

    static var blurs: Bool { wanted == .gpui && !reducesTransparency }

    static var summary: String {
        guard wanted != active else { return "glass: \(active.rawValue)" }
        let reason = systemReducesTransparency ? "the system reduces transparency"
            : reducesTransparency ? "the processor draws the window" : "this renderer has no effects for \(wanted.rawValue)"
        return "glass: \(active.rawValue), \(reason)"
    }

    private static var reported: String?

    static func report() {
        guard Log.verbose, summary != reported else { return }
        reported = summary
        Log.warn(summary)
    }
}

public enum GlassHost {
    static var size = CGSize.zero
    public static var scale = 2.0
    public static var capturing = false
}
