enum SceneVignette3D {
    static func intensity(_ value: Float, linear: Bool = false, ascii: Bool = false) -> Float {
        guard value.isFinite, !linear, !ascii else { return 0 }
        return max(0, min(1, value))
    }
}
