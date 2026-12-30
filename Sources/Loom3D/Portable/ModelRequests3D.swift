import Foundation
import LoomModelPayload

public enum Loom3D {
    public static var modelLoader: ((_ name: String, _ completion: @escaping (Data?) -> Void) -> Void)?

    public static func registerModel(name: String, payload: ModelPreviewPayload) {
        ModelLibrary.register(name: name, payload: payload)
    }

    public static func unregisterModel(name: String) {
        ModelLibrary.unregister(name: name)
    }
}
