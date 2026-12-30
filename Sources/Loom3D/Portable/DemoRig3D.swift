import LoomModelPayload

public enum DemoRig3D {
    public static let walkSpeed: Float = 1.2

    public static func payload() -> ModelPreviewPayload { .demo(rig: true) }

    public static func register(named name: String = "rig.glb") {
        ModelLibrary.register(name: name, payload: payload())
    }
}
