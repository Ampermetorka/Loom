public enum LoomGlassWaves {
    public static var enabled: () -> Bool = { LoomControlLens.enabled() }

    static var available: Bool {
        #if arch(arm64)
        if #available(macOS 26.0, *) { return LoomGlassTemplates.available }
        #endif
        return false
    }
}
